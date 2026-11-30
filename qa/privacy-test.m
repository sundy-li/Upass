// Compile as a separate executable, never linked to the distributable.
#define UPASS_NATIVE_QA 1
#import "../native/privacy.m"
#import <assert.h>
int main(void) {
  @autoreleasepool {
    up_privacy_start();
    up_touch();
    assert(!up_should_lock());
    atomic_store(&mustLock, true);
    assert(!up_copy((const unsigned char *)"fake", 4));
    assert(up_should_lock());
    assert(!up_should_lock());
    atomic_store(&lastInput, nowSeconds() - 301);
    assert(up_should_lock());
    up_set_lock_seconds(1200);
    assert(!up_should_lock());
    up_set_lock_seconds(60);
    assert(up_should_lock());
    NSNotificationCenter *workspace = NSWorkspace.sharedWorkspace.notificationCenter;
    up_touch();
    [workspace postNotificationName:NSWorkspaceWillSleepNotification object:nil];
    assert(up_should_lock());
    up_set_lock_seconds(0);
    atomic_store(&lastInput, nowSeconds() - 301);
    [workspace postNotificationName:NSWorkspaceWillSleepNotification object:nil];
    assert(!up_should_lock());
    assert(up_copy((const unsigned char *)"test-only", 9));
    up_touch();
    up_set_lock_seconds(300);
    assert(up_copy((const unsigned char *)"test-only", 9));
    assert([board().types containsObject:@"org.nspasteboard.ConcealedType"]);
    [board() clearContents];
    [board() setString:@"new-content" forType:NSPasteboardTypeString];
    up_clear();
    assert([[board() stringForType:NSPasteboardTypeString]
        isEqualToString:@"new-content"]);
    assert(up_copy((const unsigned char *)"test-only", 9));
    up_clear();
    assert(![board() stringForType:NSPasteboardTypeString]);
    assert(up_copy((const unsigned char *)"timer-fixture", 13));
    NSDate *limit = [NSDate dateWithTimeIntervalSinceNow:35];
    while ([board() stringForType:NSPasteboardTypeString] &&
           limit.timeIntervalSinceNow > 0) {
      [NSRunLoop.mainRunLoop
          runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.2]];
    }
    assert(![board() stringForType:NSPasteboardTypeString]);
    [board() releaseGlobally];
    puts("PASS: idle/lock policy, concealment, ownership, lock clear and real "
         "30-second expiry (private pasteboard)");
    return 0;
  }
}
