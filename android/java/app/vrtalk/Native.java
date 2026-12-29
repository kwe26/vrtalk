package app.vrtalk;

/** Ume herself, in Rust: see android/native/src/glue.rs. */
final class Native {
    static { System.loadLibrary("ume"); }

    /** Returns what the setup and settings show, as JSON. */
    static native String start(String folder);
    static native String about();
    static native void choose(String what, String value);
    /** A touch on her or the chess board, as shares of the screen; stroked: the finger moved. Only on the drawing thread. */
    static native void touch(float x, float y, boolean stroked);
    /** Fingers on the picture: how much further apart, where, and moved by how much; a factor of 0 shows all again. */
    static native void pinch(float factor, float x, float y, float dx, float dy, float aspect);
    /** 0 while nobody speaks, 1 while somebody does, 2 after a sentence. */
    static native int utterance(short[] samples);
    static native void screenHear(short[] samples);
    static native void configure(String name, String language);
    /** Returns what went wrong, or an empty text. */
    static native String connect(String key);
    static native void say(String words);
    static native void hear(short[] sound);
    static native void forget();
    /** A file put aside for this, which is then deleted. Slow, so never on the main thread. */
    static native void document(String path, String name, boolean photo);
    static native String documentText();
    static native byte[] documentFile();
    /** head: the sample her voice has reached, or -1 when nothing plays. */
    static native String poll(int head, boolean recording, boolean typing);
    static native short[] sound();
    /** service: the class whose look, point and perform see and touch the screen. */
    static native boolean screenStart(Class<?> service);
    static native String screenPoll();
    static native void screenAllow(boolean yes);
    static native void screenStop();
    static native void surface();
    /** Returns 0 until she is there, 2 while she changes clothes, otherwise 1. */
    static native int draw(int width, int height);

    private Native() {}
}
