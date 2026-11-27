// Compile as a separate executable, never linked to the distributable.
#define UPASS_NATIVE_QA 1
#import "../native/privacy.m"
#import <assert.h>
int main(void) {
  @autoreleasepool {
    up_touch();
    assert(!up_should_lock());
    atomic_store(&mustLock, true);
    assert(!up_copy((const unsigned char *)"fake", 4));
    assert(up_should_lock());
    assert(!up_should_lock());
    atomic_store(&lastInput, nowSeconds() - 301);
    assert(up_should_lock());
    up_touch();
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
