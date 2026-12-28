// A virtual HiDPI display for the recording, kept alive while the process runs.
#import <Cocoa/Cocoa.h>
@interface CGVirtualDisplayDescriptor : NSObject
@property(retain) dispatch_queue_t queue; @property(retain) NSString *name;
@property uint32_t maxPixelsWide, maxPixelsHigh, productID, vendorID, serialNum; @property CGSize sizeInMillimeters;
@end
@interface CGVirtualDisplayMode : NSObject
- (instancetype)initWithWidth:(uint32_t)w height:(uint32_t)h refreshRate:(double)r;
@end
@interface CGVirtualDisplaySettings : NSObject
@property uint32_t hiDPI; @property(retain) NSArray *modes;
@end
@interface CGVirtualDisplay : NSObject
- (instancetype)initWithDescriptor:(CGVirtualDisplayDescriptor *)d; - (BOOL)applySettings:(CGVirtualDisplaySettings *)s;
@property(readonly) uint32_t displayID;
@end
int main(int c, char **v) { @autoreleasepool {
  [NSApplication sharedApplication];
  uint32_t w = atoi(v[1]), h = atoi(v[2]);
  CGVirtualDisplayDescriptor *d = [CGVirtualDisplayDescriptor new];
  d.queue = dispatch_get_main_queue(); d.name = @"Video"; d.maxPixelsWide = w*2; d.maxPixelsHigh = h*2;
  d.sizeInMillimeters = CGSizeMake(w*0.2, h*0.2); d.productID = 0x1234; d.vendorID = 0x3456; d.serialNum = 1;
  CGVirtualDisplay *s = [[CGVirtualDisplay alloc] initWithDescriptor:d];
  CGVirtualDisplaySettings *t = [CGVirtualDisplaySettings new]; t.hiDPI = 1;
  t.modes = @[[[CGVirtualDisplayMode alloc] initWithWidth:w height:h refreshRate:60]];
  printf("applied %d id %u\n", [s applySettings:t], s.displayID); fflush(stdout); sleep(2);
  CGDirectDisplayID main = CGMainDisplayID(), all[8]; uint32_t n; CGGetOnlineDisplayList(8, all, &n);
  CGDisplayConfigRef cfg; CGBeginDisplayConfiguration(&cfg);
  CGConfigureDisplayOrigin(cfg, s.displayID, 0, 0);
  for (uint32_t i=0;i<n;i++) if (all[i]!=s.displayID) CGConfigureDisplayOrigin(cfg, all[i], w, 0);
  printf("configured %d\n", CGCompleteDisplayConfiguration(cfg, kCGConfigureForSession)); sleep(2);
  CGGetOnlineDisplayList(8, all, &n);
  for (uint32_t i=0;i<n;i++) { CGRect b=CGDisplayBounds(all[i]); CGDisplayModeRef m=CGDisplayCopyDisplayMode(all[i]);
    printf("display %u main %d at %.0f,%.0f %.0fx%.0f px %zux%zu\n", all[i], CGDisplayIsMain(all[i]), b.origin.x,b.origin.y,b.size.width,b.size.height, m?CGDisplayModeGetPixelWidth(m):0, m?CGDisplayModeGetPixelHeight(m):0); }
  printf("was main %u\n", main); fflush(stdout); [[NSRunLoop mainRunLoop] run];
} }
