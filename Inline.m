// GPUI owns the view hierarchy and clipping. Only the bundled page may talk to the host.
#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>
#import <dispatch/dispatch.h>
#import <stdatomic.h>

// Dispatch owns the source for the app lifetime. Rust reads the generation
// on its existing maintenance tick and frees UI resources on the UI thread.
unsigned int kimi_memory_pressure(void) {
    static dispatch_source_t source;
    static dispatch_once_t once;
    static _Atomic unsigned int generation;
    dispatch_once(&once, ^{
        source = dispatch_source_create(DISPATCH_SOURCE_TYPE_MEMORYPRESSURE, 0,
            DISPATCH_MEMORYPRESSURE_WARN | DISPATCH_MEMORYPRESSURE_CRITICAL,
            dispatch_get_main_queue());
        if (source) {
            dispatch_source_set_event_handler(source, ^{
                atomic_fetch_add_explicit(&generation, 1, memory_order_relaxed);
            });
            dispatch_resume(source);
        }
    });
    return atomic_load_explicit(&generation, memory_order_relaxed);
}

typedef void (*Emit)(void *, const char *);
typedef void (*Dispose)(void *);

@interface KimiInline : NSObject <WKScriptMessageHandler, WKNavigationDelegate>
@property(nonatomic) void *context;
@property(nonatomic) Emit emit;
@property(nonatomic) Dispose dispose;
@property(nonatomic, strong) NSDictionary *config;
@property(nonatomic) BOOL started;
@end

@implementation KimiInline
- (void)dealloc {
    if (_dispose) _dispose(_context);
}
- (void)webView:(WKWebView *)web decidePolicyForNavigationAction:(WKNavigationAction *)action
    decisionHandler:(void (^)(WKNavigationActionPolicy))decide {
    BOOL local = !_started && action.targetFrame.mainFrame &&
        [action.request.URL.absoluteString isEqualToString:@"about:blank"];
    decide(local ? WKNavigationActionPolicyAllow : WKNavigationActionPolicyCancel);
}
- (void)webView:(WKWebView *)web didFinishNavigation:(WKNavigation *)navigation {
    if (_started) return;
    _started = YES;
    [web callAsyncJavaScript:@"startStudy(config);return true" arguments:@{@"config":_config}
        inFrame:nil inContentWorld:WKContentWorld.pageWorld completionHandler:^(__unused id value, NSError *error) {
            if (error) [self failed];
        }];
    _config = nil;
}
- (void)failed { _emit(_context, "{\"kind\":\"error\"}"); }
- (void)webView:(WKWebView *)web didFailProvisionalNavigation:(WKNavigation *)n withError:(NSError *)error { [self failed]; }
- (void)webViewWebContentProcessDidTerminate:(WKWebView *)web { [self failed]; }
- (void)userContentController:(WKUserContentController *)controller didReceiveScriptMessage:(WKScriptMessage *)msg {
    if (!msg.frameInfo.mainFrame || ![msg.body isKindOfClass:NSString.class]) return;
    NSString *s = msg.body;
    if (s.length <= 64000) _emit(_context, s.UTF8String);
}
@end

// context is owned by the message handler, retained for the lifetime of its WKWebView.
void *kimi_inline_new(const char *json, void *context, Emit emit, Dispose dispose) {
    KimiInline *bridge = [KimiInline new];
    bridge.context = context;
    bridge.emit = emit;
    bridge.dispose = dispose;
    NSData *bytes = [NSData dataWithBytes:json length:strlen(json)];
    bridge.config = [NSJSONSerialization JSONObjectWithData:bytes options:0 error:nil];
    static NSString *html;
    if (!html) {
        NSURL *url = [NSBundle.mainBundle URLForResource:@"study" withExtension:@"html"];
        if (url) html = [NSString stringWithContentsOfURL:url encoding:NSUTF8StringEncoding error:nil];
    }
    if (!html || !bridge.config) return NULL;
    WKWebViewConfiguration *options = [WKWebViewConfiguration new];
    options.websiteDataStore = WKWebsiteDataStore.nonPersistentDataStore;
    options.preferences.javaScriptCanOpenWindowsAutomatically = NO;
    [options.userContentController addScriptMessageHandler:bridge name:@"kimiStudy"];
    WKWebView *web = [[WKWebView alloc] initWithFrame:NSMakeRect(0, 0, 540, 340) configuration:options];
    web.navigationDelegate = bridge;
    [web loadHTMLString:html baseURL:nil];
    return (__bridge_retained void *)web;
}
void kimi_inline_review(void *raw, const char *json) {
    WKWebView *web = (__bridge WKWebView *)raw;
    [web callAsyncJavaScript:@"if(typeof setReview==='function'){const cfg=JSON.parse(value);studyAppearance(cfg.theme,cfg.reduce);setReview(cfg.review)}" arguments:@{@"value":@(json)}
        inFrame:nil inContentWorld:WKContentWorld.pageWorld completionHandler:nil];
}
void kimi_inline_release(void *raw) {
    WKWebView *web = (__bridge_transfer WKWebView *)raw;
    web.navigationDelegate = nil;
    [web.configuration.userContentController removeScriptMessageHandlerForName:@"kimiStudy"];
    [web stopLoading];
}

// GPUI assigns unique titles before displaying the chat windows. Ignore panels
// and any other windows. Preserve the frame on the originating display.
static NSRect singleFrame;
static NSRect chatArea;
static CGFloat previewX;
static NSWindow *chatWindow(bool claude) {
    NSString *title = claude ? @"Claude · 基米奈" : @"基米奈";
    for (NSWindow *w in NSApp.windows)
        if (![w isKindOfClass:NSPanel.class] && [w.title isEqualToString:title]) return w;
    return nil;
}

bool kimi_reduce_motion(void) {
    return NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion;
}

bool kimi_prepare_split(bool claude) {
    NSWindow *w = chatWindow(claude);
    if (!w || (w.styleMask & NSWindowStyleMaskFullScreen)) return false;
    NSScreen *screen = w.screen ?: NSScreen.mainScreen;
    if (NSWidth(screen.visibleFrame) < 848) return false;
    singleFrame = w.frame;
    chatArea = screen.visibleFrame;
    previewX = NSMaxX(screen.frame) - 4;
    return true;
}

void kimi_tile(bool preview) {
    dispatch_async(dispatch_get_main_queue(), ^{
        NSWindow *left = chatWindow(false), *right = chatWindow(true);
        if (!left || !right) return;
        NSRect r = chatArea;
        r.size.width = floor((NSWidth(chatArea) - 8) / 2);
        for (NSWindow *w in @[left,right]) {
            if (w == right) r.origin.x = NSMaxX(chatArea) - NSWidth(r);
            if (preview) {
                NSLog(@"tile %ld %@ %@", (long)w.windowNumber, w.title, NSStringFromRect(r));
                r.origin.x = previewX;
            }
            [w setFrame:r display:YES];
        }
    });
}

void kimi_restore(bool claude, bool preview) {
    NSWindow *w = chatWindow(claude);
    NSRect frame = singleFrame;
    dispatch_async(dispatch_get_main_queue(), ^{
        if (!w || (w.styleMask & NSWindowStyleMaskFullScreen)) return;
        [w setFrame:frame display:YES];
        if (preview) NSLog(@"restore %ld %@ %@", (long)w.windowNumber, w.title, NSStringFromRect(w.frame));
        else [w makeKeyAndOrderFront:nil];
    });
}
