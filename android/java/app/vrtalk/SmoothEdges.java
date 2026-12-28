package app.vrtalk;

import android.opengl.GLSurfaceView;
import javax.microedition.khronos.egl.EGL10;
import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.egl.EGLDisplay;

/** Asks for a surface with smooth edges (4 samples), or a plain one where there is none. */
final class SmoothEdges implements GLSurfaceView.EGLConfigChooser {
    private static final int ES3 = 0x40;

    @Override public EGLConfig chooseConfig(EGL10 egl, EGLDisplay display) {
        for (int samples : new int[] {4, 0}) {
            int[] wanted = {
                EGL10.EGL_RED_SIZE, 8, EGL10.EGL_GREEN_SIZE, 8, EGL10.EGL_BLUE_SIZE, 8, EGL10.EGL_ALPHA_SIZE, 8,
                EGL10.EGL_DEPTH_SIZE, 24, EGL10.EGL_RENDERABLE_TYPE, ES3,
                EGL10.EGL_SAMPLE_BUFFERS, samples > 0 ? 1 : 0, EGL10.EGL_SAMPLES, samples, EGL10.EGL_NONE,
            };
            int[] count = new int[1];
            EGLConfig[] found = new EGLConfig[64];
            if (!egl.eglChooseConfig(display, wanted, found, found.length, count)) continue;
            int[] value = new int[1];
            for (int i = 0; i < count[0]; i++) {
                // The list may start with deeper colours than asked for, which the glow cannot copy.
                if (egl.eglGetConfigAttrib(display, found[i], EGL10.EGL_RED_SIZE, value) && value[0] == 8
                        && egl.eglGetConfigAttrib(display, found[i], EGL10.EGL_ALPHA_SIZE, value) && value[0] == 8) {
                    return found[i];
                }
            }
        }
        throw new IllegalArgumentException("This phone cannot show 3D pictures (OpenGL ES 3).");
    }
}
