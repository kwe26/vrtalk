package app.vrtalk;

import android.media.AudioAttributes;
import android.media.AudioFormat;
import android.media.AudioRecord;
import android.media.AudioTrack;
import android.media.MediaRecorder;
import java.util.Arrays;

/** Her voice and the microphone. */
final class Sound {
    static final int MIC_RATE = 16000;
    /** The speech service takes at most 30 seconds. */
    static final int MAX_SECONDS = 29;

    private AudioTrack track;
    private int length;
    private volatile AudioRecord mic;
    private Thread listener;
    private short[] heard;
    private volatile int count;

    void play(short[] samples, int rate, float volume) {
        hush();
        if (samples.length == 0) return;
        AudioTrack t = null;
        try {
            t = new AudioTrack.Builder()
                    .setAudioAttributes(new AudioAttributes.Builder()
                            .setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build())
                    .setAudioFormat(new AudioFormat.Builder().setSampleRate(rate)
                            .setEncoding(AudioFormat.ENCODING_PCM_16BIT).setChannelMask(AudioFormat.CHANNEL_OUT_MONO).build())
                    .setTransferMode(AudioTrack.MODE_STATIC)
                    .setBufferSizeInBytes(samples.length * 2)
                    .build();
            t.write(samples, 0, samples.length);
            t.setVolume(volume);
            t.play();
            track = t;
            length = samples.length;
        } catch (RuntimeException e) {
            // Without a speaker her words are still shown.
            if (t != null) t.release();
        }
    }

    /** The sample being played, or -1 when nothing plays. */
    int head() {
        if (track == null) return -1;
        int at = track.getPlaybackHeadPosition();
        if (at >= length || track.getPlayState() != AudioTrack.PLAYSTATE_PLAYING) {
            hush();
            return -1;
        }
        return at;
    }

    void hush() {
        if (track != null) {
            track.release();
            track = null;
        }
    }

    boolean recording() {
        return mic != null;
    }

    boolean full() {
        return count >= MIC_RATE * MAX_SECONDS;
    }

    /** The microphone must already be allowed. */
    boolean listen() {
        AudioRecord r = null;
        try {
            int least = AudioRecord.getMinBufferSize(MIC_RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT);
            r = new AudioRecord(MediaRecorder.AudioSource.VOICE_RECOGNITION, MIC_RATE, AudioFormat.CHANNEL_IN_MONO,
                    AudioFormat.ENCODING_PCM_16BIT, Math.max(least, MIC_RATE));
            r.startRecording();
            if (r.getRecordingState() != AudioRecord.RECORDSTATE_RECORDING) throw new IllegalStateException();
        } catch (RuntimeException e) {
            if (r != null) r.release();
            return false;
        }
        final AudioRecord from = r;
        final short[] into = new short[MIC_RATE * MAX_SECONDS];
        heard = into;
        count = 0;
        mic = r;
        listener = new Thread(() -> {
            while (mic == from && count < into.length) {
                int n = from.read(into, count, Math.min(1600, into.length - count));
                if (n <= 0) break;
                count += n;
            }
        }, "microphone");
        listener.start();
        return true;
    }

    /** What was heard until now. */
    short[] soFar() {
        return mic == null ? new short[0] : Arrays.copyOf(heard, count);
    }

    /** Stops and returns what was heard. */
    short[] stop() {
        AudioRecord r = mic;
        mic = null;
        if (r == null) return new short[0];
        try {
            r.stop();
            listener.join(1000);
        } catch (IllegalStateException e) {
            // It had stopped by itself.
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
        r.release();
        return Arrays.copyOf(heard, count);
    }
}
