// AppKit event fixtures only: no global keyboard events or permissions.
#import "../native/recorder.m"
#import <assert.h>
static NSEvent *key(unsigned short code, NSString *text, NSEventModifierFlags flags) {
    return [NSEvent keyEventWithType:NSEventTypeKeyDown location:NSZeroPoint modifierFlags:flags timestamp:0 windowNumber:0 context:nil characters:text charactersIgnoringModifiers:text isARepeat:NO keyCode:code];
}
int main(void) { @autoreleasepool {
    [NSApplication sharedApplication];
    UpassRecorder *r=[UpassRecorder new];
    assert(!recordEvent(r,nil,key(40,@"k",0)) && atomic_load(&r->result)==-2);
    NSEvent *space=key(49,@" ",NSEventModifierFlagShift|NSEventModifierFlagCommand);
    assert(!recordEvent(r,nil,space) && atomic_load(&r->result)==0xc20);
    assert(!recordEvent(r,nil,key(53,@"\033",0)) && atomic_load(&r->result)==-1);
    NSEvent *l=key(37,@"l",NSEventModifierFlagCommand);
    r=[UpassRecorder new]; assert(recordEvent(r,nil,l)==l && atomic_load(&r->result)==-1);
    puts("PASS: invalid key, captured chord, Escape cancel, manual lock passthrough");
}return 0;}
