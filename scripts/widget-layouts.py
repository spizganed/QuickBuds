#!/usr/bin/env python3
# Generates the widget layouts: the three page layouts and the three resizable shapes, plus the level picker grids, in the two layout families.
# Edit here, run `python3 scripts/widget-layouts.py` from the repo root, commit the XML with it.
# Nothing and Material share one structure; they differ in fonts, spacing (GEO), text sizes and, at runtime, boxes. Glass takes Material's.
import os
RES = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "app", "src", "main", "res", "layout") + os.sep
IMG = 'android:scaleType="fitXY" android:importantForAccessibility="no"'
# Every clickable view gets it: pushed down while held (res/animator/widget_press.xml).
PRESS = 'android:stateListAnimator="@animator/widget_press"'
# The layout family, set by the loop at the end: "n" Nothing (tighter inset, dot digits; widget_*_n layouts), "md" Material (bigger
# numbers; widget_*_md). N: True for Nothing. The boxes themselves are painted at runtime (QuickBudsWidget.paint / panelColor).
S = "md"
N = False
# The pages' spacing in dp, per style; QuickBudsWidget.Geo mirrors it, keep them equal. side / vert: page padding; gap
# between the 4x2's panels and between buttons.
GEO = {"n": dict(side=3, vert=7, gap=4),
       "md": dict(side=5, vert=8, gap=4)}
# The 4x2 battery page's percentage size.
PCT = {"n": 20, "md": 24}
def g(k): return GEO[S][k]
def pad(): return f"{g('side')}dp"
def gap(): return f"{g('gap')}dp"
def page_pad(): return f'android:paddingTop="{g("vert")}dp" android:paddingBottom="{g("vert")}dp" android:paddingStart="{pad()}" android:paddingEnd="{pad()}"'

def img(i, src="widget_panel"):
    return f'<ImageView android:id="@+id/{i}" android:layout_width="match_parent" android:layout_height="match_parent" android:src="@drawable/{src}" {IMG} />'

def text(i, sp, extra="", height=None):
    # An ImageView the renderer fills with the text drawn in Doto or Google Sans Flex (launchers
    # ignore @font/ in widget XML); its height is 1.2 x the text size, and the bitmap scales to it. height="wrap_content":
    # the renderer sets its own size (the Connect chip picks 14sp or 18sp), so the bitmap's own height decides.
    h = f'"{height}"' if height else f'"{round(sp * 1.2, 2):g}dp"'
    return (f'<ImageView android:id="@+id/{i}" android:layout_width="wrap_content" android:layout_height={h} '
            f'android:adjustViewBounds="true" android:scaleType="fitCenter" {extra}/>')

def panel(side, first, pct, label, last=False):
    # The 4x2 and 3x2: the renderer sizes the ring from the widget's real size (QuickBudsWidget.rowRing), and ring + texts
    # sit centred as one group.
    m = '' if first else f'android:layout_marginStart="{gap()}"'
    # Nothing: 6dp margins and gaps.
    inner_pad = (f'android:paddingTop="3dp" android:paddingBottom="3dp" android:paddingStart="{3 if first else 1}dp" android:paddingEnd="{3 if last else 1}dp"'
                 if N else 'android:padding="4dp"')
    return f'''<FrameLayout android:id="@+id/w_panel_{side}" android:layout_width="0dp" android:layout_height="match_parent" android:layout_weight="1" {m}>
{img(f"w_panel_{side}_bg")}
{img(f"w_panel_{side}_stroke", "widget_panel_stroke")}
<LinearLayout android:layout_width="match_parent" android:layout_height="match_parent" android:orientation="vertical" android:gravity="center" {inner_pad}>
{ring(side, 'android:scaleType="center"')}
{text(f"w_pct_{side}", pct, f'android:layout_marginTop="{5 if N else 2}dp" ')}
{text(f"w_label_{side}", label)}
</LinearLayout>
</FrameLayout>'''

def battery(size):
    # Square and tall sizes: three equal rings in a triangle, both buds on top and the case below. The renderer sizes them
    # (QuickBudsWidget.fit) and centres the group with this page's padding. The two rows overlap: the case ring sits between
    # the buds' numbers, and its own number beside it, so no number costs ring size. 4x2 and 3x2: three panels in a row.
    if size == "s":
        fit = 'android:adjustViewBounds="true" android:scaleType="fitCenter"'
        bud = lambda side: f'''<LinearLayout android:id="@+id/w_panel_{side}" {W1} {WH} android:orientation="vertical" android:gravity="center_horizontal">
{ring(side, fit)}
{dyn_text(f"w_pct_{side}", 'android:layout_marginTop="2dp" ')}
</LinearLayout>'''
        return f'''<FrameLayout android:id="@+id/w_page0" {MW} {MH} android:layoutDirection="ltr" {page_pad()}>
<LinearLayout {MW} {WH} android:orientation="horizontal">
{bud("left")}
{bud("right")}
</LinearLayout>
<FrameLayout android:id="@+id/w_panel_case" {MW} {WH} android:layout_gravity="bottom">
{ring("case", fit, ' android:layout_gravity="center_horizontal"')}
<LinearLayout {MW} {WH} android:layout_gravity="bottom" android:orientation="horizontal">
<FrameLayout {W1} {WH} />
<FrameLayout {W1} {WH}>
{dyn_text("w_pct_case", 'android:layout_gravity="center_horizontal" ')}
</FrameLayout>
</LinearLayout>
</FrameLayout>
</FrameLayout>'''
    pct = PCT[S]
    panels = "\n".join([panel("left", True, pct, 12), panel("case", False, pct, 12), panel("right", False, pct, 12, True)])
    return f'''<FrameLayout android:id="@+id/w_page0" android:layout_width="match_parent" android:layout_height="match_parent">
<LinearLayout android:layout_width="match_parent" android:layout_height="match_parent" android:orientation="horizontal" {page_pad()}>
{panels}
</LinearLayout>
</FrameLayout>'''

def ring(side, attrs, at=""):
    # A battery ring, and the box where the launcher plays the frames of a connect or disconnect (widget_frames.xml) over it.
    return f'''<FrameLayout android:layout_width="wrap_content" android:layout_height="wrap_content"{at}>
<ImageView android:id="@+id/w_ring_{side}" android:layout_width="wrap_content" android:layout_height="wrap_content" {attrs} android:importantForAccessibility="no" />
<FrameLayout android:id="@+id/w_frames_{side}" android:layout_width="match_parent" android:layout_height="match_parent" />
</FrameLayout>'''

def flip0(content):
    # Button 0's content twice: a widget with one button slides from one to the other when its mode changes
    # (QuickBudsWidget.newContent). [content] takes the id prefix.
    return f'''<ViewFlipper android:id="@+id/w_q0_flip" android:layout_width="match_parent" android:layout_height="match_parent" android:inAnimation="@anim/widget_enter_right" android:outAnimation="@anim/widget_exit_left">
{content("w_q0")}
{content("w_r0")}
</ViewFlipper>'''

def sel(i, body):
    # The highlight that glides between two buttons (QuickBudsWidget.glide): its padding is its place. The launcher runs the
    # move: animateLayoutChanges animates the highlight's bounds when a view appears beside it, and {i}_go is that view.
    # clipToPadding: the padding is the new place already while the highlight is still on its way to it.
    # The fill is a background: a view keeps it at its own size while the launcher animates its bounds, but an image keeps the size of the last layout.
    # Material's and Glass's fill goes under the buttons in [body]; Nothing's outline goes over them, because its buttons are opaque.
    s = f'''<FrameLayout android:id="@+id/{i}" android:layout_width="match_parent" android:layout_height="match_parent" android:animateLayoutChanges="true" android:clipToPadding="false" android:visibility="gone">
<ImageView android:id="@+id/{i}_img" android:layout_width="match_parent" android:layout_height="match_parent" android:background="@drawable/widget_panel" android:importantForAccessibility="no" />
<FrameLayout android:id="@+id/{i}_go" android:layout_width="0dp" android:layout_height="0dp" android:visibility="gone" />
</FrameLayout>'''
    return body + "\n" + s if N else s + "\n" + body

def quick(size):
    """Controls page (2026-09-28): ANC (opens the level picker), T, A, LL as four equal buttons,
    one row on the 4x2, else a 2x2 grid. Unused buttons and an unused second row (w_row1) are GONE, so the others fill
    the page. Button 0 has a second line (w_q0_sub) for a page with one button."""
    # Nothing: the dot icon fills the free height. Material: a vector at a fixed size.
    icon = ('android:layout_width="match_parent" android:layout_height="0dp" android:layout_weight="1" android:scaleType="centerInside"' if N
            else 'android:layout_width="36dp" android:layout_height="36dp" android:scaleType="fitCenter"')
    def inner(k, q):
        sub = "\n" + text(f"{q}_sub", 13, extra='android:layout_marginTop="2dp" android:visibility="gone" ', height="wrap_content")
        return f'''<LinearLayout{f' android:id="@+id/{q}_in"' if k == 0 else ''} android:layout_width="match_parent" android:layout_height="match_parent" android:orientation="vertical" android:gravity="center" android:padding="{4 if S == "md" else 8}dp">
<ImageView android:id="@+id/{q}_icon" {icon} android:importantForAccessibility="no" />
{text(f"{q}_label", 17 if S == "md" else 15, extra='android:layout_marginTop="4dp" ', height="wrap_content")}{sub if k == 0 else ""}
</LinearLayout>'''
    def btn(k, first):
        m = '' if first else f' android:layout_marginStart="{gap()}"'
        return f'''<FrameLayout android:id="@+id/w_q{k}" android:layout_width="0dp" android:layout_height="match_parent" android:layout_weight="1"{m} {PRESS}>
{img(f"w_q{k}_bg")}
{img(f"w_q{k}_stroke", "widget_panel_stroke")}
{flip0(lambda q: inner(0, q)) if k == 0 else inner(k, f"w_q{k}")}
</FrameLayout>'''
    row = lambda ks, top: f'''<LinearLayout{'' if top else ' android:id="@+id/w_row1"'} android:layout_width="match_parent" android:layout_height="0dp" android:layout_weight="1" android:orientation="horizontal"{'' if top else f' android:layout_marginTop="{gap()}"'}>
{chr(10).join(btn(k, i == 0) for i, k in enumerate(ks))}
</LinearLayout>'''
    rows = row((0, 1, 2, 3), True) if size == "m" else row((0, 1), True) + "\n" + row((2, 3), False)
    box = f'''<LinearLayout android:layout_width="match_parent" android:layout_height="match_parent" android:orientation="vertical">
{rows}
</LinearLayout>'''
    return f'''<FrameLayout android:id="@+id/w_page1" android:layout_width="match_parent" android:layout_height="match_parent" {page_pad()}>
{sel("w_qsel", box)}
</FrameLayout>'''

def grid(icon, sp, shape="grid"):
    # Nothing: the icon fills the cell's free height, as on the mode button (2026-09-28: too much dead space).
    cell_box = ('android:layout_width="match_parent" android:layout_height="0dp" android:layout_weight="1" android:scaleType="centerInside"' if N
                else f'android:layout_width="{icon}dp" android:layout_height="{icon}dp"')
    def cell(k, first):
        if shape == "col":
            m = '' if first else f' android:layout_marginTop="{gap()}"'
            return f'''<FrameLayout android:id="@+id/w_cell{k}" android:layout_width="match_parent" android:layout_height="0dp" android:layout_weight="1"{m} {PRESS}>
{img(f"w_cell{k}_bg")}
{img(f"w_cell{k}_stroke", "widget_panel_stroke")}
<LinearLayout android:layout_width="match_parent" android:layout_height="match_parent" android:orientation="vertical" android:gravity="center" android:padding="2dp">
<ImageView android:id="@+id/w_cell{k}_icon" {cell_box} android:importantForAccessibility="no" />
{text(f"w_cell{k}_label", sp, extra='android:layout_marginTop="2dp" ')}
</LinearLayout>
</FrameLayout>'''
        m = '' if first else f' android:layout_marginStart="{gap()}"'
        return f'''<FrameLayout android:id="@+id/w_cell{k}" android:layout_width="0dp" android:layout_height="match_parent" android:layout_weight="1"{m} {PRESS}>
{img(f"w_cell{k}_bg")}
{img(f"w_cell{k}_stroke", "widget_panel_stroke")}
<LinearLayout android:layout_width="match_parent" android:layout_height="match_parent" android:orientation="vertical" android:gravity="center" android:padding="4dp">
<ImageView android:id="@+id/w_cell{k}_icon" {cell_box} android:importantForAccessibility="no" />
{text(f"w_cell{k}_label", sp, extra='android:layout_marginTop="4dp" ')}
</LinearLayout>
</FrameLayout>'''
    row = lambda ks: "\n".join(cell(k, i == 0) for i, k in enumerate(ks))
    if shape in ("row", "col"):
        # The strip's and the column's level picker: every level in one row or one column. w_grid_row1 stays
        # as an empty view, so the renderer sets the same ids on every grid.
        orient = "horizontal" if shape == "row" else "vertical"
        return f'''<?xml version="1.0" encoding="utf-8"?>
<!-- Mode list in one {"row" if shape == "row" else "column"}, included by the strip and column layouts' list page. Generated by
     scripts/widget-layouts.py: colours, icons and texts are set at runtime by widget/AncWidgetProvider.kt. -->
<LinearLayout xmlns:android="http://schemas.android.com/apk/res/android"
    android:id="@+id/w_grid" android:layout_width="match_parent" android:layout_height="match_parent" android:orientation="{orient}">
{row(range(6))}
<FrameLayout android:id="@+id/w_grid_row1" android:layout_width="0dp" android:layout_height="0dp" />
</LinearLayout>
'''
    return f'''<?xml version="1.0" encoding="utf-8"?>
<!-- Mode list grid, included by the widget page layouts' list page. Generated by
     scripts/widget-layouts.py: colours, icons and texts are set at runtime by widget/AncWidgetProvider.kt. -->
<LinearLayout xmlns:android="http://schemas.android.com/apk/res/android"
    android:id="@+id/w_grid" android:layout_width="match_parent" android:layout_height="match_parent" android:orientation="vertical">
<LinearLayout android:layout_width="match_parent" android:layout_height="0dp" android:layout_weight="1" android:orientation="horizontal">
{row((0, 1, 2))}
</LinearLayout>
<LinearLayout android:id="@+id/w_grid_row1" android:layout_width="match_parent" android:layout_height="0dp" android:layout_weight="1" android:orientation="horizontal" android:layout_marginTop="{gap()}">
{row((3, 4, 5))}
</LinearLayout>
</LinearLayout>
'''

def chip():
    # The Connect chip over the battery page while disconnected (the renderer shows it and hides it again on connect).
    return f'''<FrameLayout android:id="@+id/w_conn" android:layout_width="wrap_content" android:layout_height="56dp" android:layout_gravity="center" android:visibility="gone" {PRESS}>
<ImageView android:id="@+id/w_conn_bg" android:layout_width="match_parent" android:layout_height="match_parent" android:src="@drawable/widget_panel" {IMG} />
<ImageView android:id="@+id/w_conn_stroke" android:layout_width="match_parent" android:layout_height="match_parent" android:src="@drawable/widget_panel_stroke" {IMG} />
<LinearLayout android:layout_width="wrap_content" android:layout_height="match_parent" android:orientation="horizontal" android:gravity="center_vertical" android:paddingStart="24dp" android:paddingEnd="24dp">
<ImageView android:id="@+id/w_conn_dot" android:layout_width="12dp" android:layout_height="12dp" android:src="@drawable/ic_status_dot_empty" android:scaleType="fitCenter" android:importantForAccessibility="no" />
{text("w_conn_text", 18, extra='android:layout_marginStart="10dp" ', height="wrap_content")}
</LinearLayout>
</FrameLayout>
<FrameLayout android:id="@+id/w_connv" android:layout_width="wrap_content" android:layout_height="wrap_content" android:layout_gravity="center" android:visibility="gone" {PRESS}>
<LinearLayout android:layout_width="wrap_content" android:layout_height="wrap_content" android:orientation="vertical" android:gravity="center_horizontal" android:paddingStart="8dp" android:paddingEnd="8dp" android:paddingTop="10dp" android:paddingBottom="10dp">
<ImageView android:id="@+id/w_connv_dot" android:layout_width="24dp" android:layout_height="24dp" android:src="@drawable/ic_bluetooth" android:scaleType="fitCenter" android:importantForAccessibility="no" />
{text("w_connv_text", 11, extra='android:layout_marginTop="6dp" ', height="wrap_content")}
</LinearLayout>
</FrameLayout>'''

def glass_chip():
    # Glass's own Connect chip: a 44dp capsule the renderer draws as a bitmap (QuickBudsWidget.glassChip), with a
    # 6dp dot, an 8dp gap and 18dp padding each side. The two other styles keep the chip above.
    return f'''<FrameLayout android:id="@+id/w_gconn" android:layout_width="wrap_content" android:layout_height="44dp" android:layout_gravity="center" android:visibility="gone" {PRESS}>
<ImageView android:id="@+id/w_gconn_bg" android:layout_width="match_parent" android:layout_height="match_parent" android:src="@drawable/widget_panel" {IMG} />
<LinearLayout android:layout_width="wrap_content" android:layout_height="match_parent" android:orientation="horizontal" android:gravity="center_vertical" android:paddingStart="18dp" android:paddingEnd="18dp">
<ImageView android:id="@+id/w_gconn_dot" android:layout_width="6dp" android:layout_height="6dp" android:src="@drawable/ic_status_dot_empty" android:scaleType="fitCenter" android:importantForAccessibility="no" />
<ImageView android:id="@+id/w_gconn_text" android:layout_width="wrap_content" android:layout_height="wrap_content" android:adjustViewBounds="true" android:scaleType="fitCenter" android:layout_marginStart="8dp" />
</LinearLayout>
</FrameLayout>'''

# Resizable shapes (QuickBudsWidget.Shape): the layouts a widget takes at sizes of one row or one column.
# The renderer sizes the rings, numbers and tiles from the widget's real size (QuickBudsWidget.fit), so these only
# arrange. Each keeps the ids the renderer sets; a shape without some part leaves it out and the renderer skips it.
# PP: a battery panel's inner padding per style, mirrored by QuickBudsWidget.fit. GAP: between panels and tiles.
PP = {"n": 4, "md": 2}
GAP = 5
W1 = 'android:layout_width="0dp" android:layout_weight="1"'
H1 = 'android:layout_height="0dp" android:layout_weight="1"'
MW = 'android:layout_width="match_parent"'
MH = 'android:layout_height="match_parent"'
WH = 'android:layout_height="wrap_content"'
# Gaps as dividers, so a GONE panel or tile leaves no margin behind.
DIV = 'android:showDividers="middle" android:divider="@drawable/widget_gap"'

def dyn_text(i, extra=""):
    # A number sized at runtime: the renderer draws it as a bitmap at its real size.
    return f'<ImageView android:id="@+id/{i}" android:layout_width="wrap_content" {WH} android:adjustViewBounds="true" android:scaleType="fitCenter" {extra}/>'

def unit(side, w, h, across=False):
    # A battery panel: the ring, its number under it (across: beside it). The wear label stays hidden.
    num = 'android:layout_marginStart="8dp" ' if across else 'android:layout_marginTop="2dp" '
    return f'''<FrameLayout android:id="@+id/w_panel_{side}" {w} {h}>
{img(f"w_panel_{side}_bg")}
{img(f"w_panel_{side}_stroke", "widget_panel_stroke")}
<LinearLayout {MW} {MH} android:orientation="{"horizontal" if across else "vertical"}" android:gravity="center" android:padding="{PP[S]}dp">
{ring(side, 'android:adjustViewBounds="true" android:scaleType="fitCenter"')}
{dyn_text(f"w_pct_{side}", num)}
{text(f"w_label_{side}", 11.5, extra='android:visibility="gone" ')}
</LinearLayout>
</FrameLayout>'''

def tile(k, w, h, icon):
    # A control tile; Nothing's dot icon fills the free height, the others a vector at [icon] dp.
    ic = (f'{MW} {H1} android:scaleType="centerInside"' if N
          else f'android:layout_width="{icon}dp" android:layout_height="{icon}dp" android:scaleType="fitCenter"')
    inner = lambda q: f'''<LinearLayout{f' android:id="@+id/{q}_in"' if k == 0 else ''} {MW} {MH} android:orientation="vertical" android:gravity="center" android:padding="4dp">
<ImageView android:id="@+id/{q}_icon" {ic} android:importantForAccessibility="no" />
{text(f"{q}_label", 12, extra='android:layout_marginTop="2dp" ')}
</LinearLayout>'''
    return f'''<FrameLayout android:id="@+id/w_q{k}" {w} {h} {PRESS}>
{img(f"w_q{k}_bg")}
{img(f"w_q{k}_stroke", "widget_panel_stroke")}
{flip0(inner) if k == 0 else inner(f"w_q{k}")}
</FrameLayout>'''

def lin(orient, attrs, body):
    return f'<LinearLayout {attrs} android:orientation="{orient}" {DIV}>\n{body}\n</LinearLayout>'

def tiles(ks, w, h, icon):
    return "\n".join(tile(k, w, h, icon) for k in ks)

SHAPES = {
    # One row: the three units, then up to 4 tiles, all the same width.
    "strip": lambda: lin("horizontal", f'{MW} {MH} android:gravity="center_vertical"',
                         "\n".join(unit(s, W1, MH) for s in ("left", "case", "right")) + "\n" + tiles(range(4), W1, MH, 22)),
    # One column: the units, then up to 4 tiles, all the same height.
    "column": lambda: lin("vertical", f'{MW} {MH}',
                          "\n".join(unit(s, MW, H1) for s in ("left", "case", "right")) + "\n" + tiles(range(4), MW, H1, 22)),
    # Battery only, one cell wide: one row per unit, the number beside the ring.
    "list": lambda: lin("vertical", f'{MW} {MH}', "\n".join(unit(s, MW, H1, True) for s in ("left", "case", "right"))),
}
# The level picker each shape includes.
SHAPE_GRID = {"strip": "_row", "column": "_col"}

def shape_layout(name, sfx):
    return f'''<?xml version="1.0" encoding="utf-8"?>
<!-- Resizable widget, shape "{name}" (QuickBudsWidget.Shape). Generated by scripts/widget-layouts.py. Outer ViewFlipper
     w_pages: w_content, then the mode list w_page2. Sizes, colours, icons and texts are set at runtime by
     widget/AncWidgetProvider.kt; a view added here needs its line in the renderer. -->
<FrameLayout xmlns:android="http://schemas.android.com/apk/res/android"
    android:id="@+id/w_root" {MW} {MH}>
{img("w_bg", "widget_bg")}
<ViewFlipper android:id="@+id/w_pages" {MW} {MH} android:inAnimation="@anim/widget_enter_left" android:outAnimation="@anim/widget_exit_right" android:animateFirstView="true">
<FrameLayout android:id="@+id/w_content" {MW} {MH} {page_pad()}>
{sel("w_qsel", SHAPES[name]())}
</FrameLayout>
<FrameLayout android:id="@+id/w_page2" {MW} {MH} {page_pad()}>
{sel("w_csel", f'<include layout="@layout/widget_grid{SHAPE_GRID.get(name, "")}{sfx}" />')}
</FrameLayout>
</ViewFlipper>
{chip()}
{glass_chip()}
</FrameLayout>
'''

def dots(size):
    # The two-page widgets' page dots, in their own strip at the bottom (QuickBudsWidget.DOTS_DP). The triangle has no strip:
    # its bottom corner is free.
    # The renderer shows them; the current one is a pill.
    at = 'bottom|start" android:layout_marginStart="16dp' if size == "s" else "bottom|center_horizontal"
    return f'''<LinearLayout android:id="@+id/w_dots" android:layout_width="wrap_content" android:layout_height="wrap_content" android:layout_gravity="{at}" android:layout_marginBottom="6dp" android:orientation="horizontal" android:visibility="gone">
<ImageView android:id="@+id/w_dot0" android:layout_width="wrap_content" android:layout_height="wrap_content" android:src="@drawable/widget_dot" android:importantForAccessibility="no" />
<ImageView android:id="@+id/w_dot1" android:layout_width="wrap_content" android:layout_height="wrap_content" android:layout_marginStart="4dp" android:src="@drawable/widget_dot" android:importantForAccessibility="no" />
</LinearLayout>'''

TITLE = {"s": "2x2 and tall", "m": "4x2", "w": "3x2"}
for S in ("n", "md"):
    N = S == "n"
    sfx = "_" + S
    open(RES + f"widget_grid{sfx}.xml", "w").write(grid(26, 12.5))
    open(RES + f"widget_grid_row{sfx}.xml", "w").write(grid(26, 12.5, "row"))
    open(RES + f"widget_grid_col{sfx}.xml", "w").write(grid(26, 12.5, "col"))
    for name in SHAPES:
        out = shape_layout(name, sfx)
        out = "\n".join(l.replace("  />", " />").replace(" >", ">") if l.startswith("<") else l for l in out.split("\n"))
        open(RES + f"widget_{name}{sfx}.xml", "w").write(out)
    for size, name in (("s", "widget_pages"), ("m", "widget_pages_m"), ("w", "widget_pages_w")):
        out = f'''<?xml version="1.0" encoding="utf-8"?>
<!-- {TITLE[size]} widget. Generated as one family with the other sizes. Outer ViewFlipper
     w_pages: w_content, then the mode list w_page2. Inside w_content, one ViewFlipper per page, each an empty
     FrameLayout then the page, so each page has its own direction: w_slide0 (the battery page w_page0, in and out on
     the left) and w_slide1 (the controls page w_page1, in and out on the right). w_pages' layout animation brings the
     pages in once when the buds connect (the host inflates this layout then). Colours, icons and texts are set at runtime by
     widget/AncWidgetProvider.kt; a view added here needs its line in the renderer. -->
<FrameLayout xmlns:android="http://schemas.android.com/apk/res/android"
    android:id="@+id/w_root" android:layout_width="match_parent" android:layout_height="match_parent">
{img("w_bg", "widget_bg")}
<ViewFlipper android:id="@+id/w_pages" android:layout_width="match_parent" android:layout_height="match_parent" android:inAnimation="@anim/widget_enter_left" android:outAnimation="@anim/widget_exit_right" android:animateFirstView="true">
<FrameLayout android:id="@+id/w_content" android:layout_width="match_parent" android:layout_height="match_parent">
<ViewFlipper android:id="@+id/w_slide0" android:layout_width="match_parent" android:layout_height="match_parent" android:inAnimation="@anim/widget_enter_left" android:outAnimation="@anim/widget_exit_left" android:animateFirstView="true">
<FrameLayout android:layout_width="match_parent" android:layout_height="match_parent" />
{battery(size)}
</ViewFlipper>
<ViewFlipper android:id="@+id/w_slide1" android:layout_width="match_parent" android:layout_height="match_parent" android:inAnimation="@anim/widget_enter_right" android:outAnimation="@anim/widget_exit_right" android:animateFirstView="true">
<FrameLayout android:layout_width="match_parent" android:layout_height="match_parent" />
{quick(size)}
</ViewFlipper>
{dots(size)}
</FrameLayout>
<FrameLayout android:id="@+id/w_page2" android:layout_width="match_parent" android:layout_height="match_parent" {page_pad()}>
{sel("w_csel", f'<include layout="@layout/widget_grid{sfx}" />')}
</FrameLayout>
</ViewFlipper>
{chip()}
{glass_chip()}
</FrameLayout>
'''
        out = "\n".join(l.replace("  />", " />").replace(" >", ">") if l.startswith("<") else l for l in out.split("\n"))
        open(RES + name + sfx + ".xml", "w").write(out)
# The frames of a ring that fills or empties: the launcher flips through them by itself (QuickBudsWidget.sweep). A flipper starts
# over after its last child, so an outer one leaves w_frames in the views that repeat the last frame, and then holds
# that frame for HOLDS * 0.5 s. The final update takes the view out long before that.
FRAMES = 36
HOLDS = 8
def frame(i): return f'<ImageView android:id="@+id/{i}" {MW} {MH} android:scaleType="fitCenter" android:importantForAccessibility="no" />'
open(RES + "widget_frames.xml", "w").write(f'''<?xml version="1.0" encoding="utf-8"?>
<!-- The frames of one battery ring. Generated by scripts/widget-layouts.py; widget/AncWidgetProvider.kt sets the pictures. -->
<ViewFlipper xmlns:android="http://schemas.android.com/apk/res/android" {MW} {MH} android:autoStart="true" android:flipInterval="500">
<ViewFlipper android:id="@+id/w_frames" {MW} {MH} android:autoStart="true" android:flipInterval="15">
{chr(10).join(frame(f"w_f{i}") for i in range(FRAMES))}
</ViewFlipper>
{chr(10).join(frame(f"w_hold{i}") for i in range(HOLDS))}
</ViewFlipper>
''')
print("ok")
