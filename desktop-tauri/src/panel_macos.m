// The quick panel in a native NSPopover under the menu bar icon. It also opens over a full-screen app (report 385).
// The panel's web view lives in its hidden Tauri window and moves into the popover while that is open.
// Built without ARC. Main thread only.
#import <AppKit/AppKit.h>
#include <stdbool.h>

@interface QBPopover : NSObject <NSPopoverDelegate> {
@public
    NSPopover *popover;
    NSView *web;   // Retained while the popover is open.
    NSView *home;  // The window's content view, retained while the popover is open.
    void (*onClose)(void);
}
@end

static QBPopover *s_panel = nil;

@implementation QBPopover
- (void)popoverDidClose:(NSNotification *)notification {
    // The web view goes home, so nothing of the window stays referenced while the panel is closed.
    web.frame = home.bounds;
    [home addSubview:web];
    [web release];
    web = nil;
    [home release];
    home = nil;
    popover.delegate = nil;
    [popover autorelease];
    popover = nil;
    onClose();
}
@end

/// Opens the popover under the icon. False: the icon or the web view is missing.
bool qb_popover_show(void *status_item, void *ns_window, double width, double height, void (*on_close)(void)) {
    if (!s_panel) s_panel = [[QBPopover alloc] init];
    if (s_panel->popover) return true;
    NSStatusBarButton *button = ((NSStatusItem *)status_item).button;
    NSView *home = ((NSWindow *)ns_window).contentView;
    NSView *web = nil;
    for (NSView *v in home.subviews) {
        if ([v isKindOfClass:NSClassFromString(@"WKWebView")]) web = v;
    }
    if (!button || !web) return false;

    s_panel->onClose = on_close;
    s_panel->web = [web retain];
    s_panel->home = [home retain];
    NSRect frame = NSMakeRect(0, 0, width, height);
    NSViewController *vc = [[NSViewController alloc] init];
    vc.view = [[[NSView alloc] initWithFrame:frame] autorelease];
    web.frame = frame;
    web.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    [vc.view addSubview:web];

    NSPopover *p = [[NSPopover alloc] init];
    p.behavior = NSPopoverBehaviorTransient;
    p.delegate = s_panel;
    p.contentViewController = vc;
    p.contentSize = frame.size;
    [vc release];
    s_panel->popover = p;
    [NSApp activateIgnoringOtherApps:YES];
    [p showRelativeToRect:button.bounds ofView:button preferredEdge:NSRectEdgeMinY];
    [web.window makeFirstResponder:web];
    return true;
}

bool qb_popover_shown(void) { return s_panel && s_panel->popover; }

void qb_popover_resize(double width, double height) {
    if (qb_popover_shown()) s_panel->popover.contentSize = NSMakeSize(width, height);
}

/// True: the popover was open and closes now; `on_close` runs when it is gone.
bool qb_popover_close(void) {
    if (!qb_popover_shown()) return false;
    [s_panel->popover close];
    return true;
}
