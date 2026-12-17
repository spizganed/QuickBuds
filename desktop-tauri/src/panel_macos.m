#import <AppKit/AppKit.h>
#include <stdbool.h>
#include <stdint.h>

@interface QBMacTrayHandler : NSObject <NSPopoverDelegate> {
@public
    NSStatusItem *statusItem;
    NSPopover *popover;
    NSWindow *backingWindow;
    NSView *attachedView;
    void (*onClick)(void);
    void (*onClose)(void);
}
@end

static QBMacTrayHandler *s_handler = nil;

@implementation QBMacTrayHandler
- (instancetype)initWithIcon:(const uint8_t *)bytes len:(size_t)len click:(void (*)(void))click close:(void (*)(void))close {
    if ((self = [super init])) {
        onClick = click;
        onClose = close;
        NSData *data = [NSData dataWithBytes:bytes length:len];
        NSImage *img = [[NSImage alloc] initWithData:data];
        [img setSize:NSMakeSize(18.0, 18.0)];
        [img setTemplate:YES];

        statusItem = [[[NSStatusBar systemStatusBar] statusItemWithLength:NSVariableStatusItemLength] retain];
        statusItem.button.image = img;
        statusItem.button.toolTip = @"QuickBuds";
        statusItem.button.target = self;
        statusItem.button.action = @selector(handleClick:);
        [img release];
    }
    return self;
}

- (void)handleClick:(id)sender {
    if (popover && [popover isShown]) {
        [popover performClose:sender];
        return;
    }
    if (onClick) onClick();
}

- (void)popoverDidClose:(NSNotification *)notification {
    NSPopover *closedPopover = (NSPopover *)notification.object;
    if (closedPopover != popover) return;

    if (backingWindow && attachedView) {
        NSView *container = [backingWindow contentView];
        if (container) {
            attachedView.frame = container.bounds;
            attachedView.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
            [container addSubview:attachedView];
        }
    }
    popover.contentViewController = nil;
    popover.delegate = nil;
    [popover release];
    popover = nil;
    if (onClose) onClose();
}

- (void)dealloc {
    [attachedView release];
    if (popover) {
        popover.delegate = nil;
        [popover release];
    }
    if (statusItem) {
        [[NSStatusBar systemStatusBar] removeStatusItem:statusItem];
        [statusItem release];
    }
    [super dealloc];
}
@end

void qb_macos_tray_init(const uint8_t *icon_bytes, size_t icon_len, void (*on_click)(void), void (*on_close)(void)) {
    if (s_handler) return;
    s_handler = [[QBMacTrayHandler alloc] initWithIcon:icon_bytes len:icon_len click:on_click close:on_close];
}

bool qb_macos_popover_is_shown(void) {
    return s_handler && s_handler->popover && [s_handler->popover isShown];
}

void qb_macos_popover_show(void *ns_win_ptr, double width, double height) {
    if (!s_handler || !ns_win_ptr) return;
    NSWindow *win = (NSWindow *)ns_win_ptr;
    if (s_handler->popover && [s_handler->popover isShown]) {
        s_handler->popover.contentSize = NSMakeSize(width, height);
        return;
    }
    NSStatusBarButton *btn = s_handler->statusItem.button;
    if (!btn) return;

    if (s_handler->backingWindow && s_handler->backingWindow != win) {
        [s_handler->attachedView release];
        s_handler->attachedView = nil;
        s_handler->backingWindow = nil;
    }

    NSView *view = s_handler->attachedView;
    if (!view) {
        NSView *container = [win contentView];
        view = container.subviews.firstObject;
    }
    if (!view) return;
    [win orderOut:nil];

    view.hidden = NO;
    view.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    NSViewController *vc = [[NSViewController alloc] init];
    vc.view = view;

    [s_handler->attachedView release];
    s_handler->attachedView = [view retain];
    s_handler->backingWindow = win;

    if (s_handler->popover) {
        s_handler->popover.delegate = nil;
        [s_handler->popover release];
    }
    NSPopover *pop = [[NSPopover alloc] init];
    pop.behavior = NSPopoverBehaviorTransient;
    pop.animates = YES;
    pop.delegate = s_handler;
    pop.contentViewController = vc;
    pop.contentSize = NSMakeSize(width, height);
    s_handler->popover = pop;
    [vc release];

    [pop showRelativeToRect:btn.bounds ofView:btn preferredEdge:NSRectEdgeMinY];
    [NSApp activateIgnoringOtherApps:YES];
}

void qb_macos_popover_forget_window(void *ns_win_ptr) {
    if (!s_handler || !ns_win_ptr || s_handler->backingWindow != (NSWindow *)ns_win_ptr) return;
    [s_handler->attachedView release];
    s_handler->attachedView = nil;
    s_handler->backingWindow = nil;
}

void qb_macos_popover_resize(double width, double height) {
    if (!s_handler || !s_handler->popover || ![s_handler->popover isShown]) return;
    s_handler->popover.contentSize = NSMakeSize(width, height);
}

void qb_macos_popover_close(void) {
    if (!s_handler || !s_handler->popover || ![s_handler->popover isShown]) return;
    [s_handler->popover performClose:nil];
}
