/*
 * Copyright (c) 2026, the UNOS developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

// Plays through UNOS's own sound file, /run/unos/sound. It takes 48 kHz, 16-bit stereo as it is written, says how much of
// it has been heard when it is read, and is open only while there is something to play.

#include <AK/Array.h>
#include <AK/ConditionVariable.h>
#include <AK/Math.h>
#include <AK/Mutex.h>
#include <AudioServer/PlatformAudio.h>
#include <AudioServer/PlaybackStreamUnos.h>
#include <LibCore/EventLoop.h>
#include <LibCore/ThreadedPromise.h>
#include <LibThreading/Thread.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <unistd.h>

namespace Audio {

static constexpr u32 SAMPLE_RATE = 48000;
static constexpr u32 CHANNELS = 2;
static constexpr u32 PERIOD_FRAMES = 1024;
static constexpr auto SHORT_WAIT = AK::Duration::from_milliseconds(10);

static AK::Duration duration_of(i64 frames)
{
    return AK::Duration::from_time_units(frames, 1, SAMPLE_RATE);
}

using Promise = NonnullRefPtr<Core::ThreadedPromise<void>>;

class Device {
    AK_MAKE_NONCOPYABLE(Device);

public:
    Device() = default;
    ~Device() { close(); }

    bool is_open() const { return m_fd >= 0; }

    ErrorOr<void> open()
    {
        m_fd = ::open(unos_sound_file, O_RDWR | O_NONBLOCK | O_CLOEXEC);
        if (m_fd < 0)
            return Error::from_errno(errno);
        return {};
    }

    void close()
    {
        if (m_fd >= 0)
            ::close(m_fd);
        m_fd = -1;
    }

    // What is written and not heard yet.
    i64 queued_frames() const
    {
        Array<u64, 2> written_and_heard {};
        if (::read(m_fd, written_and_heard.data(), sizeof(written_and_heard)) != sizeof(written_and_heard))
            return 0;
        return static_cast<i64>(written_and_heard[0] - written_and_heard[1]);
    }

    void wait_for_room()
    {
        pollfd descriptor { .fd = m_fd, .events = POLLOUT, .revents = 0 };
        (void)poll(&descriptor, 1, 20);
    }

    // Returns the frames taken, which are none when the buffer is full.
    ErrorOr<size_t> write(ReadonlySpan<i16> samples)
    {
        auto written = ::write(m_fd, samples.data(), samples.size() * sizeof(i16));
        if (written >= 0)
            return static_cast<size_t>(written) / (CHANNELS * sizeof(i16));
        if (errno == EAGAIN || errno == EINTR)
            return 0;
        return Error::from_errno(errno);
    }

private:
    int m_fd { -1 };
};

class UnosState final : public AtomicRefCounted<UnosState> {
public:
    enum class Mode {
        Suspended,
        Playing,
        Draining,
        Stopped,
    };

    UnosState(OutputState initial_state, u32 target_latency_ms, PlaybackStream::AudioDataRequestCallback callback)
        : m_control_loop(Core::EventLoop::current())
        , m_callback(move(callback))
        , m_target_frames(max<i64>(static_cast<i64>(SAMPLE_RATE) * target_latency_ms / 1000, PERIOD_FRAMES))
        , m_mode(initial_state == OutputState::Playing ? Mode::Playing : Mode::Suspended)
    {
    }

    Promise change_mode(Mode mode)
    {
        auto promise = Core::ThreadedPromise<void>::create();
        MutexLocker locker(m_mutex);
        if (m_mode == Mode::Stopped) {
            promise->reject(Error::from_string_literal("The sound stream has stopped"));
            return promise;
        }
        // Drains that are overtaken count as done, as nothing waits for them any more.
        m_done.extend(exchange(m_waiting, {}));
        m_waiting.append(promise);
        m_mode = mode;
        m_discards |= mode == Mode::Suspended;
        m_wake.signal();
        return promise;
    }

    void stop()
    {
        MutexLocker locker(m_mutex);
        m_mode = Mode::Stopped;
        m_wake.signal();
    }

    void notify()
    {
        MutexLocker locker(m_mutex);
        m_wake.signal();
    }

    void set_volume(double volume) { m_volume = static_cast<float>(volume); }

    // On the control loop's thread.
    void set_on_output_lost(Function<void()> callback) { m_on_output_lost = move(callback); }

    intptr_t run()
    {
        Device device;
        Vector<float> mix;
        Vector<i16> samples;
        mix.resize(PERIOD_FRAMES * CHANNELS);
        samples.resize(PERIOD_FRAMES * CHANNELS);
        ReadonlySpan<i16> unwritten;
        auto next_request = MonotonicTime::now();

        while (true) {
            Mode mode;
            Vector<Promise> done;
            bool discards;
            {
                MutexLocker locker(m_mutex);
                while (m_mode == Mode::Suspended && m_done.is_empty() && m_waiting.is_empty())
                    m_wake.wait();
                mode = m_mode;
                discards = exchange(m_discards, false);
                done = exchange(m_done, {});
                if (mode == Mode::Suspended || mode == Mode::Stopped)
                    done.extend(exchange(m_waiting, {}));
            }
            if (discards || mode == Mode::Suspended || mode == Mode::Stopped) {
                device.close();
                unwritten = {};
            }
            for (auto& promise : done)
                promise->resolve();
            if (mode == Mode::Stopped)
                return 0;
            if (mode == Mode::Suspended)
                continue;

            if (mode == Mode::Playing) {
                if (!device.is_open()) {
                    if (auto result = device.open(); result.is_error()) {
                        fail(result.release_error());
                        continue;
                    }
                }
                settle(Mode::Playing);
            }

            if (!unwritten.is_empty()) {
                auto written = device.write(unwritten);
                if (written.is_error()) {
                    device.close();
                    unwritten = {};
                    fail(written.release_error());
                    continue;
                }
                unwritten = unwritten.slice(written.value() * CHANNELS);
                if (!unwritten.is_empty())
                    device.wait_for_room();
                continue;
            }

            auto queued = device.is_open() ? device.queued_frames() : 0;
            if (mode == Mode::Draining) {
                if (queued > 0) {
                    pause_for(mode, min(SHORT_WAIT, duration_of(queued)));
                    continue;
                }
                device.close();
                MutexLocker locker(m_mutex);
                if (m_mode == Mode::Draining)
                    m_mode = Mode::Suspended;
                continue;
            }

            // The mix has silence for a page that has nothing ready. So an empty device is filled at a pace that pages can
            // follow, about twice as fast as it plays.
            auto now = MonotonicTime::now();
            auto wait = max(duration_of(queued + PERIOD_FRAMES - m_target_frames), next_request - now);
            if (wait > AK::Duration::zero()) {
                pause_for(mode, wait);
                continue;
            }
            next_request = now + SHORT_WAIT;
            auto frames = m_callback(mix.span(), now + duration_of(queued));
            if (frames.is_empty()) {
                pause_for(mode, SHORT_WAIT);
                continue;
            }
            auto volume = m_volume.load();
            for (size_t i = 0; i < frames.size(); ++i)
                samples[i] = static_cast<i16>(clamp(frames[i] * volume, -1.0f, 1.0f) * 32767.0f);
            unwritten = samples.span().trim(frames.size());
        }
    }

private:
    void pause_for(Mode mode, AK::Duration duration)
    {
        MutexLocker locker(m_mutex);
        if (m_mode == mode && m_done.is_empty())
            m_wake.wait_for(duration);
    }

    // Answers whoever asked for the mode, unless another one has been asked for since.
    void settle(Mode mode)
    {
        Vector<Promise> waiting;
        {
            MutexLocker locker(m_mutex);
            if (m_mode == mode)
                waiting = exchange(m_waiting, {});
        }
        for (auto& promise : waiting)
            promise->resolve();
    }

    void fail(Error error)
    {
        warnln("The sound device cannot play: {}", error);
        Vector<Promise> waiting;
        {
            MutexLocker locker(m_mutex);
            if (m_mode != Mode::Stopped)
                m_mode = Mode::Suspended;
            waiting = exchange(m_waiting, {});
        }
        for (auto& promise : waiting)
            promise->reject(Error::copy(error));
        if (!waiting.is_empty())
            return;
        // It was playing, so nobody waits for an answer.
        m_control_loop.deferred_invoke([self = NonnullRefPtr(*this)] {
            if (auto callback = move(self->m_on_output_lost))
                callback();
        });
    }

    Core::EventLoop& m_control_loop;
    PlaybackStream::AudioDataRequestCallback m_callback;
    i64 m_target_frames { 0 };
    Function<void()> m_on_output_lost;
    Atomic<float> m_volume { 1.0f };

    Mutex m_mutex;
    ConditionVariable m_wake { m_mutex };
    Mode m_mode;
    bool m_discards { false };
    // Asked for the current mode, and overtaken by a later one.
    Vector<Promise> m_waiting;
    Vector<Promise> m_done;
};

class PlaybackStreamUnos final : public PlaybackStream {
public:
    explicit PlaybackStreamUnos(NonnullRefPtr<UnosState> state)
        : m_state(move(state))
    {
    }

    virtual ~PlaybackStreamUnos() override
    {
        m_state->set_on_output_lost(nullptr);
        m_state->stop();
    }

    virtual SampleSpecification sample_specification() const override { return { SAMPLE_RATE, ChannelMap::stereo() }; }
    virtual StringView name() const override { return "UNOS"sv; }

    virtual Promise resume() override { return m_state->change_mode(UnosState::Mode::Playing); }
    virtual Promise drain_buffer_and_suspend() override { return m_state->change_mode(UnosState::Mode::Draining); }
    virtual Promise discard_buffer_and_suspend() override { return m_state->change_mode(UnosState::Mode::Suspended); }
    virtual void notify_data_available() override { m_state->notify(); }

    virtual Promise set_volume(double volume) override
    {
        m_state->set_volume(volume);
        auto promise = Core::ThreadedPromise<void>::create();
        promise->resolve();
        return promise;
    }

    virtual void set_on_output_lost(Function<void()> callback) override { m_state->set_on_output_lost(move(callback)); }

private:
    NonnullRefPtr<UnosState> m_state;
};

NonnullRefPtr<PlaybackStream::CreatePromise> create_platform_playback_stream(OutputState initial_state, u32 target_latency_ms, PlaybackStream::AudioDataRequestCallback callback)
{
    // A device that others have filled may be free when there is something to play.
    if (access(unos_sound_file, F_OK) < 0)
        return PlaybackStream::CreatePromise::rejected(Error::from_string_literal("This computer has no sound device"));

    auto state = make_ref_counted<UnosState>(initial_state, target_latency_ms, move(callback));
    auto thread = Threading::Thread::try_create("Audio Output"sv, [state] { return state->run(); });
    if (thread.is_error())
        return PlaybackStream::CreatePromise::rejected(thread.release_error());
    thread.value()->start();
    thread.value()->detach();
    auto promise = PlaybackStream::CreatePromise::construct();
    promise->resolve(adopt_ref(*new PlaybackStreamUnos(move(state))));
    return promise;
}

}
