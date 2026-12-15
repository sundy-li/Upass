#import <AppKit/AppKit.h>
#import <stdatomic.h>
// AppKit pasteboard and event observations stay on the main queue; NSH runs
// its state machine on a separate engine thread. Never read someone else's
// pasteboard.
// The test binary substitutes a private pasteboard; no QA step reads or writes
// the user's clipboard.
static NSPasteboard *board(void) {
#ifdef UPASS_NATIVE_QA
  static NSPasteboard *isolated;
  if (!isolated)
    isolated = [NSPasteboard pasteboardWithUniqueName];
  return isolated;
#else
  return NSPasteboard.generalPasteboard;
#endif
}
// Only remember the app that invoked Quick Access. No keystrokes, clipboard reads or Accessibility permissions.
static NSRunningApplication *previousApp;
void up_agent_focus(void) {
  dispatch_async(dispatch_get_main_queue(), ^{ [NSApp activateIgnoringOtherApps:YES];
    for (NSWindow *w in NSApp.windows) if (w.canBecomeMainWindow && w.level == NSNormalWindowLevel) { [w deminiaturize:nil]; [w makeKeyAndOrderFront:nil]; break; }
  });
}
void up_quick_activate(void) {
  void (^work)(void) = ^{ NSRunningApplication *app = NSWorkspace.sharedWorkspace.frontmostApplication;
    previousApp = app.processIdentifier != NSProcessInfo.processInfo.processIdentifier ? app : nil;
    [NSApp activateIgnoringOtherApps:YES]; };
  if (NSThread.isMainThread) work(); else dispatch_sync(dispatch_get_main_queue(),work);
}
void up_quick_return(void) {
  dispatch_async(dispatch_get_main_queue(), ^{ if (NSApp.isActive && previousApp && !previousApp.terminated) [previousApp activateWithOptions:0]; previousApp=nil; });
}
static NSInteger owned = -1;
static _Atomic(bool) mustLock = false;
static _Atomic(unsigned long long) lockGeneration = 0;
unsigned long long up_lock_generation(void) { return atomic_load(&lockGeneration); }
static _Atomic(unsigned long long) lastInput = 0;
static unsigned long long nowSeconds(void) {
  return (unsigned long long)NSProcessInfo.processInfo.systemUptime;
}
static _Atomic(unsigned long long) lockSeconds = 300;
void up_set_lock_seconds(unsigned long long seconds) { atomic_store(&lockSeconds, seconds); }
static bool timedOut(unsigned long long now, unsigned long long last) {
  unsigned long long limit = atomic_load(&lockSeconds);
  return limit && now >= last && now - last >= limit;
}
// Don't show the biometric sheet just because the idle timer fired.
// Returning to the app (or interacting with its lock screen) arms it again.
static _Atomic(unsigned long long) lastForeground = 0;
static _Atomic(unsigned long long) windowPresentation = 0;
unsigned long long up_window_presentation(void) { return atomic_load(&windowPresentation); }
bool up_ready_for_touch_id(void) {
  unsigned long long now = nowSeconds();
  return !timedOut(now, atomic_load(&lastInput)) || now < atomic_load(&lastForeground) + 5;
}
static void clearOwned(void) {
  if (owned >= 0 && board().changeCount == owned)
    [board() clearContents];
  owned = -1;
}
void up_privacy_start(void) {
  if (!NSThread.isMainThread) {
    dispatch_async(dispatch_get_main_queue(), ^{
      up_privacy_start();
    });
    return;
  }
  static dispatch_once_t once;
  dispatch_once(&once, ^{
    lastInput = nowSeconds();
    [NSNotificationCenter.defaultCenter addObserverForName:NSApplicationDidBecomeActiveNotification object:nil queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *n) {
      atomic_store(&lastForeground,nowSeconds());
    }];
    [NSEvent
        addLocalMonitorForEventsMatchingMask:(NSEventMaskKeyDown |
                                              NSEventMaskLeftMouseDown |
                                              NSEventMaskScrollWheel |
                                              NSEventMaskRightMouseDown)
                                     handler:^NSEvent *(NSEvent *e) {
                                       unsigned long long now = nowSeconds();
                                       unsigned long long prev =
                                           atomic_exchange(&lastInput, now);
                                       if (timedOut(now, prev))
                                         atomic_store(&mustLock, true);
                                       return e;
                                     }];
    void (^lock)(NSNotification *) = ^(NSNotification *__unused n) {
      atomic_fetch_add(&lockGeneration, 1);
      if (atomic_load(&lockSeconds)) atomic_store(&mustLock, true);
      clearOwned();
    };
    NSNotificationCenter *workspace =
        NSWorkspace.sharedWorkspace.notificationCenter;
    for (NSString *name in @[
           NSWorkspaceWillSleepNotification,
           NSWorkspaceScreensDidSleepNotification,
           NSWorkspaceSessionDidResignActiveNotification
         ])
      [workspace addObserverForName:name
                             object:nil
                              queue:NSOperationQueue.mainQueue
                         usingBlock:lock];
    [NSDistributedNotificationCenter.defaultCenter
        addObserverForName:@"com.apple.screenIsLocked"
                    object:nil
                     queue:NSOperationQueue.mainQueue
                usingBlock:lock];
    [NSNotificationCenter.defaultCenter
        addObserverForName:NSApplicationWillTerminateNotification
                    object:nil
                     queue:NSOperationQueue.mainQueue
                usingBlock:^(NSNotification *__unused n) {
                  clearOwned();
                }];
    [NSNotificationCenter.defaultCenter
        addObserverForName:NSWindowWillCloseNotification
                    object:nil
                     queue:NSOperationQueue.mainQueue
                usingBlock:^(NSNotification *n) {
                  if ([[(NSWindow *)n.object title] isEqualToString:@"Upass"])
                    clearOwned();
                }];
    [NSNotificationCenter.defaultCenter
        addObserverForName:NSWindowDidBecomeKeyNotification
                    object:nil
                     queue:NSOperationQueue.mainQueue
                usingBlock:^(NSNotification *n) {
                  NSWindow *w = n.object;
                  if ([w.title isEqualToString:@"Upass"]) {
                    atomic_fetch_add(&windowPresentation, 1);
                    atomic_store(&lastForeground, nowSeconds());
                    w.contentMinSize = NSMakeSize(890, 570);
                    [w setRestorable:NO];
                  }
                }];
  });
}
bool up_should_lock(void) {
  return atomic_exchange(&mustLock, false) ||
         timedOut(nowSeconds(), atomic_load(&lastInput));
}
void up_touch(void) { lastInput = nowSeconds(); }
bool up_copy(const unsigned char *bytes, size_t length) {
  __block bool ok = false;
  void (^work)(void) = ^{
    @autoreleasepool {
      NSString *s = [[NSString alloc] initWithBytes:bytes
                                             length:length
                                           encoding:NSUTF8StringEncoding];
      if (!s)
        return;
      if (atomic_load(&mustLock) || timedOut(nowSeconds(), atomic_load(&lastInput)))
        return;
      NSPasteboard *pb = board();
      [pb prepareForNewContentsWithOptions:NSPasteboardContentsCurrentHostOnly];
      NSPasteboardItem *item = [NSPasteboardItem new];
      [item setString:s forType:NSPasteboardTypeString];
      [item setData:[NSData data] forType:@"org.nspasteboard.ConcealedType"];
      [item setData:[NSData data] forType:@"org.nspasteboard.TransientType"];
      ok = [pb writeObjects:@[ item ]];
      if (!ok)
        return;
      NSInteger version = owned = pb.changeCount;
      dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 30 * NSEC_PER_SEC),
                     dispatch_get_main_queue(), ^{
                       if (owned == version)
                         clearOwned();
                     });
    }
  };
  if (NSThread.isMainThread)
    work();
  else
    dispatch_sync(dispatch_get_main_queue(), work);
  return ok;
}
void up_clear(void) {
  if (NSThread.isMainThread)
    clearOwned();
  else
    dispatch_async(dispatch_get_main_queue(), ^{
      clearOwned();
    });
}
