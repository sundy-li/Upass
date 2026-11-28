#import <AppKit/AppKit.h>
#import <stdatomic.h>

// A one-shot, window-local capture. No event tap, global monitor or input logging.
// 0 = waiting, -1 = cancelled, -2 = unsupported; positive = ASCII key + modifier bits.
@interface UpassRecorder : NSObject {
@public _Atomic(int) result;
}
@property(nonatomic,strong) id monitor;
@property(nonatomic,strong) id blur;
- (void)finish:(int)value;
@end
@implementation UpassRecorder
- (void)finish:(int)value {
    if (self.monitor) [NSEvent removeMonitor:self.monitor];
    if (self.blur) [NSNotificationCenter.defaultCenter removeObserver:self.blur];
    self.monitor = nil; self.blur = nil;
    atomic_store(&result,value);
}
@end

static int chord(NSEvent *e) {
    NSEventModifierFlags f=e.modifierFlags;
    unsigned mods=((f & NSEventModifierFlagControl)?1:0) | ((f & NSEventModifierFlagOption)?2:0) |
                  ((f & NSEventModifierFlagShift)?4:0) | ((f & NSEventModifierFlagCommand)?8:0);
    if (__builtin_popcount(mods)<2) return -2;
    NSString *text;
    if (@available(macOS 10.15, *)) text=[e charactersByApplyingModifiers:0];
    else return -2;
    if (text.length!=1) return -2;
    unsigned c=[text characterAtIndex:0];
    if (c>='A' && c<='Z') c+='a'-'A';
    if (c!=' ' && !(c>='a' && c<='z') && !(c>='0' && c<='9')) return -2;
    return (int)((mods<<8)|c);
}

static NSEvent *recordEvent(UpassRecorder *r, NSWindow *w, NSEvent *e) {
    if (atomic_load(&r->result)==-1 || e.window!=w || e.type!=NSEventTypeKeyDown) { [r finish:-1]; return e; }
    if (e.isARepeat) return nil;
    if (e.keyCode==53) { [r finish:-1]; return nil; } // Escape stays in Settings.
    NSEventModifierFlags modifiers=e.modifierFlags & (NSEventModifierFlagCommand|NSEventModifierFlagShift|NSEventModifierFlagControl|NSEventModifierFlagOption);
    if (e.keyCode==48 || (modifiers==NSEventModifierFlagCommand && [e.charactersIgnoringModifiers.lowercaseString isEqualToString:@"l"])) { [r finish:-1]; return e; } // Tab and manual lock keep working.
    int value=chord(e);
    if (value>0) [r finish:value]; else atomic_store(&r->result,-2);
    return nil;
}

void *up_recorder_begin(void) {
    UpassRecorder *r=[UpassRecorder new];
    dispatch_async(dispatch_get_main_queue(), ^{
        NSWindow *w=NSApp.keyWindow;
        if (!w || !NSApp.isActive || atomic_load(&r->result)==-1) { [r finish:-1]; return; }
        r.blur=[NSNotificationCenter.defaultCenter addObserverForName:NSWindowDidResignKeyNotification object:w queue:nil usingBlock:^(NSNotification *__unused n){ [r finish:-1]; }];
        r.monitor=[NSEvent addLocalMonitorForEventsMatchingMask:(NSEventMaskKeyDown|NSEventMaskLeftMouseDown|NSEventMaskRightMouseDown|NSEventMaskOtherMouseDown) handler:^NSEvent *(NSEvent *e){
            return recordEvent(r,w,e);
        }];
    });
    return (__bridge_retained void *)r;
}
int up_recorder_result(void *p) { UpassRecorder *r=(__bridge UpassRecorder *)p; return atomic_load(&r->result); }
void up_recorder_end(void *p) {
    UpassRecorder *r=(__bridge_transfer UpassRecorder *)p;
    atomic_store(&r->result,-1);
    dispatch_async(dispatch_get_main_queue(), ^{ [r finish:-1]; });
}
