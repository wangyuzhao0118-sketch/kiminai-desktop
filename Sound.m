// UI feedback only. Never change the system volume, notification settings or speech.
#import <AppKit/AppKit.h>
#import <AVFoundation/AVFoundation.h>
#import <stdatomic.h>

static NSString *const keys[] = { @"feedback.enabled", @"feedback.study",
    @"feedback.actions", @"feedback.roles", @"feedback.minimal", @"feedback.level" };
static int defaults[] = {1,1,1,1,0,25};
static NSUserDefaults *prefs;
static NSDictionary *bank;
static NSMutableDictionary *players;
static dispatch_queue_t queue;
static BOOL testing;
static _Atomic unsigned generation;
static void setup(void) {
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        testing = [[NSProcessInfo.processInfo.environment[@"KIMI_TEST"] componentsSeparatedByString:@","] containsObject:@"fake"];
        if (!testing) prefs = [[NSUserDefaults alloc] initWithSuiteName:@"app.kiminai.desktop"];
        NSURL *url = [NSBundle.mainBundle URLForResource:@"cues" withExtension:@"json"];
        NSData *data = url ? [NSData dataWithContentsOfURL:url] : nil;
        bank = data ? [NSJSONSerialization JSONObjectWithData:data options:0 error:nil] : nil;
        queue = dispatch_queue_create("app.kiminai.feedback",DISPATCH_QUEUE_SERIAL);
        players = [NSMutableDictionary dictionary];
    });
}
int kimi_sound_get(int index) {
    setup();
    if (index<0 || index>5) return 0;
    NSNumber *value = [prefs objectForKey:keys[index]];
    return value ? MAX(0,MIN(index==5 ? 100:1,value.intValue)) : defaults[index];
}
void kimi_sound_set(int index,int value) {
    setup();
    if (index<0 || index>5) return;
    value = MAX(0,MIN(index==5 ? 100:1,value));
    if (testing) defaults[index]=value;
    else [prefs setInteger:value forKey:keys[index]];
    atomic_fetch_add(&generation,1);
    dispatch_async(queue, ^{
        for (AVAudioPlayer *p in players.allValues) if (p.playing) [p stop];
    });
}
// All entry points are called on the main thread. Sound decoding stays off the UI thread.
void kimi_sound(const char *raw, int preview) {
    if (!raw || !kimi_sound_get(0) || (!testing && !NSApp.active)) return;
    NSString *name = @(raw);
    NSArray *spec = bank[name];
    if (spec.count!=2 || !kimi_sound_get([spec[0] intValue])) return;
    int volume = kimi_sound_get(5);
    if (volume==0 || (!preview && kimi_sound_get(4) && ![spec[1] boolValue])) return;
    static double last = -1;
    double now = NSProcessInfo.processInfo.systemUptime;
    if (!preview && now-last<([name isEqualToString:@"tick"] ? .115 : .07)) return;
    last=now;
    if (testing) { fprintf(stderr,"feedback %s %d\n",raw,volume); return; }
    unsigned token = atomic_load(&generation);
    dispatch_async(queue, ^{
        @autoreleasepool {
            if (token!=atomic_load(&generation)) return;
            AVAudioPlayer *p = players[name];
            if (!p) {
                NSURL *url = [NSBundle.mainBundle URLForResource:name withExtension:@"wav" subdirectory:@"cues"];
                if (!url) return;
                p = [[AVAudioPlayer alloc] initWithContentsOfURL:url error:nil];
                if (!p) return;
                players[name]=p;
            }
            if (token!=atomic_load(&generation) || NSProcessInfo.processInfo.systemUptime-now>.22) return;
            p.volume = volume/100.f;
            p.currentTime = 0;
            [p play];
        }
    });
}
