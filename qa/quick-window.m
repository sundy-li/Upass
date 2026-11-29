// Linked only into the standalone GUI regression. All input stays in this
// process.
#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>

// Deliver the same Carbon event as a global hotkey to NSH 0.5.1's own handler.
static BOOL hotkey(void) {
  EventRef e = NULL;
  EventHotKeyID id = {'NSHk',
                      1}; // first registration in our isolated test process
  OSStatus ok = CreateEvent(NULL, kEventClassKeyboard, kEventHotKeyPressed,
                            GetCurrentEventTime(), 0, &e);
  if (!ok)
    ok = SetEventParameter(e, kEventParamDirectObject, typeEventHotKeyID,
                           sizeof(id), &id);
  if (!ok)
    ok = SendEventToEventTarget(e, GetApplicationEventTarget());
  if (e)
    ReleaseEvent(e);
  return ok == noErr;
}
static NSView *find(NSView *v, NSString *label) {
  if ([v.accessibilityLabel containsString:label] ||
      [v.accessibilityValue isEqual:label])
    return v;
  for (NSView *child in v.subviews) {
    NSView *m = find(child, label);
    if (m)
      return m;
  }
  return nil;
}
static BOOL visible(NSView *v) {
  NSRect rect = NSIntersectionRect(v.bounds, v.visibleRect);
  return v && rect.size.height >= 10 && rect.size.width >= 32 &&
         !v.hiddenOrHasHiddenAncestor;
}
static BOOL ready(NSWindow *w) {
  return NSApp.isActive && w.keyWindow &&
         [w.firstResponder isKindOfClass:NSTextView.class];
}
static void key(NSWindow *w, NSString *text, unsigned short code) {
  NSEvent *e = [NSEvent keyEventWithType:NSEventTypeKeyDown
                                location:NSZeroPoint
                           modifierFlags:0
                               timestamp:NSProcessInfo.processInfo.systemUptime
                            windowNumber:w.windowNumber
                                 context:nil
                              characters:text
             charactersIgnoringModifiers:text
                               isARepeat:NO
                                 keyCode:code];
  [NSApp sendEvent:e];
}
static void shot(NSWindow *w, NSString *name) {
  NSView *v = w.contentView;
  NSBitmapImageRep *img = [v bitmapImageRepForCachingDisplayInRect:v.bounds];
  [v cacheDisplayInRect:v.bounds toBitmapImageRep:img];
  [[img representationUsingType:NSBitmapImageFileTypePNG properties:@{}]
      writeToFile:[[NSString stringWithUTF8String:getenv("HOME")]
                      stringByAppendingPathComponent:name]
       atomically:YES];
}
__attribute__((constructor)) static void probe(void) {
  dispatch_async(dispatch_get_main_queue(), ^{
    __block int stage = 0, ticks = 0, i = 0;
    [NSTimer
        scheduledTimerWithTimeInterval:0.12
                               repeats:YES
                                 block:^(NSTimer *unused) {
                                   NSWindow *main = nil, *quick = nil;
                                   for (NSWindow *w in NSApp.windows) {
                                     if ([w.title isEqual:@"Upass"])
                                       main = w;
                                     if ([w.title
                                             isEqual:@"Upass · Quick Access"] &&
                                         w.visible)
                                       quick = w;
                                   }
                                   if (++ticks > 60) {
                                     fprintf(stderr,
                                             "FAIL stage=%d active=%d key=%d "
                                             "responder=%s\n",
                                             stage, NSApp.isActive,
                                             quick.keyWindow,
                                             object_getClassName(
                                                 quick.firstResponder));
                                     if (quick)
                                       shot(quick, @"failed.png");
                                     exit(1);
                                   }
                                   switch (stage) {
                                   case 0:
                                     if ([find(main.contentView, @"体验演示库")
                                             accessibilityPerformPress])
                                       stage++;
                                     break;
                                   case 1:
                                     if (find(main.contentView, @"快速取用")) {
                                       [main miniaturize:nil];
                                       [NSApp deactivate];
                                       if (!hotkey())
                                         exit(2);
                                       stage++;
                                     }
                                     break;
                                   case 2:
                                     if (ready(quick) &&
                                         visible(find(quick.contentView,
                                                      @"Arc 工作空间"))) {
                                       shot(quick, @"default.png");
                                       stage++;
                                     }
                                     break;
                                   case 3:
                                     key(quick, @[ @"g", @"i", @"t" ][i],
                                         (unsigned short[]){5, 34, 17}[i]);
                                     if (++i == 3) {
                                       i = 0;
                                       stage++;
                                     }
                                     break;
                                   case 4:
                                     if (visible(find(quick.contentView,
                                                      @"Git 仓库")) &&
                                         !find(quick.contentView,
                                               @"Arc 工作空间")) {
                                       shot(quick, @"filtered.png");
                                       key(quick, @"\r", 36);
                                       stage = 10;
                                     }
                                     break;
                                   case 10:
                                     if (visible(find(quick.contentView, @"复制用户名"))) {
                                       shot(quick, @"actions.png");
                                       key(quick, @"\033", 53);
                                       stage++;
                                     }
                                     break;
                                   case 11:
                                     if (ready(quick) && visible(find(quick.contentView, @"Git 仓库")) &&
                                         !find(quick.contentView, @"Arc 工作空间")) {
                                       [main deminiaturize:nil];
                                       [main makeKeyAndOrderFront:nil];
                                       stage = 5;
                                     }
                                     break;
                                   case 5:
                                     if (main.keyWindow) {
                                       if (!hotkey())
                                         exit(2);
                                       stage++;
                                     }
                                     break;
                                   case 6:
                                     if (ready(quick)) {
                                       key(quick, @"\177", 51);
                                       if (++i == 3) {
                                         i = 0;
                                         stage++;
                                       }
                                     }
                                     break;
                                   case 7:
                                     if (visible(find(quick.contentView,
                                                      @"Arc 工作空间"))) {
                                       stage++;
                                     }
                                     break;
                                   case 8:
                                     key(quick,
                                         @[ @"a", @"l", @"e", @"r", @"t" ][i],
                                         (unsigned short[]){0, 37, 14, 15,
                                                            17}[i]);
                                     if (++i == 5)
                                       stage++;
                                     break;
                                   case 9:
                                     if (visible(find(quick.contentView,
                                                      @"没有匹配的条目"))) {
                                       shot(quick, @"empty.png");
                                       puts("PASS: inactive/minimized app, "
                                            "real field editor, default rows, "
                                            "filtered rows, contextual actions, Esc restores search, repeat summon, "
                                            "visible empty state");
                                       exit(0);
                                     }
                                     break;
                                   }
                                 }];
  });
}
