package app.vrtalk;

import android.content.Context;
import android.view.View;
import android.view.ViewGroup;

/** Puts its buttons side by side and goes on in the next row when one is full. */
final class Rows extends ViewGroup {
    private final int gap;

    Rows(Context context, int gap) {
        super(context);
        this.gap = gap;
    }

    /** Places everything, or only measures how high it gets. */
    private int arrange(int width, boolean place) {
        int x = 0, y = 0, row = 0;
        for (int i = 0; i < getChildCount(); i++) {
            View v = getChildAt(i);
            int w = Math.min(v.getMeasuredWidth(), width), h = v.getMeasuredHeight();
            if (x > 0 && x + w > width) {
                x = 0;
                y += row + gap;
                row = 0;
            }
            if (place) v.layout(x, y, x + w, y + h);
            x += w + gap;
            row = Math.max(row, h);
        }
        return y + row;
    }

    @Override protected void onMeasure(int widthSpec, int heightSpec) {
        int width = MeasureSpec.getSize(widthSpec);
        measureChildren(MeasureSpec.makeMeasureSpec(width, MeasureSpec.AT_MOST), MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED));
        setMeasuredDimension(width, arrange(width, false));
    }

    @Override protected void onLayout(boolean changed, int l, int t, int r, int b) {
        arrange(r - l, true);
    }
}
