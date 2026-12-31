// All coordinates below are in points. AX uses a top-left global origin.
static CGRect deskFit(CGRect area, CGRect fraction) {
    CGFloat w = MIN(area.size.width, MAX(240, round(area.size.width * fraction.size.width)));
    CGFloat h = MIN(area.size.height, MAX(120, round(area.size.height * fraction.size.height)));
    CGFloat x = round(area.origin.x + area.size.width * fraction.origin.x);
    CGFloat y = round(area.origin.y + area.size.height * fraction.origin.y);
    return CGRectMake(MAX(area.origin.x, MIN(x, CGRectGetMaxX(area)-w)),
                      MAX(area.origin.y, MIN(y, CGRectGetMaxY(area)-h)), w, h);
}

static NSArray *deskScreens(void) {
    __block NSMutableArray *list = [NSMutableArray array];
    void (^read)(void) = ^{
        NSArray<NSScreen *> *screens = NSScreen.screens;
        CGFloat top = NSMaxY(screens.firstObject.frame);
        for (NSScreen *s in screens) {
            NSRect r = s.visibleFrame;
            if (NSIsEmptyRect(r)) continue;
            r.origin.y = top - NSMaxY(r);
            NSNumber *screen = s.deviceDescription[@"NSScreenNumber"];
            CFUUIDRef uuid = CGDisplayCreateUUIDFromDisplayID(screen.unsignedIntValue);
            if (!uuid) continue;
            NSString *key = CFBridgingRelease(CFUUIDCreateString(NULL, uuid));
            CFRelease(uuid);
            [list addObject:@{@"key":key, @"rect":[NSValue valueWithRect:r]}];
        }
    };
    if (NSThread.isMainThread) read();
    else dispatch_sync(dispatch_get_main_queue(), read);
    return list;
}

static id deskAttr(AXUIElementRef window, CFStringRef key) {
    CFTypeRef value = NULL;
    if (AXUIElementCopyAttributeValue(window, key, &value) != kAXErrorSuccess) return nil;
    return CFBridgingRelease(value);
}
static BOOL deskBounds(AXUIElementRef window, CGRect *rect) {
    id a = deskAttr(window, kAXPositionAttribute), b = deskAttr(window, kAXSizeAttribute);
    return a && b && CFGetTypeID((__bridge CFTypeRef)a) == AXValueGetTypeID() &&
           CFGetTypeID((__bridge CFTypeRef)b) == AXValueGetTypeID() &&
           AXValueGetValue((__bridge AXValueRef)a, kAXValueCGPointType, &rect->origin) &&
           AXValueGetValue((__bridge AXValueRef)b, kAXValueCGSizeType, &rect->size) &&
           !CGRectIsEmpty(*rect) && !CGRectIsInfinite(*rect);
}
static BOOL deskSet(AXUIElementRef w, CFStringRef key, AXValueType type, const void *value) {
    AXValueRef v = AXValueCreate(type, value);
    if (!v) return NO;
    BOOL ok = AXUIElementSetAttributeValue(w, key, v) == kAXErrorSuccess;
    CFRelease(v);
    return ok;
}
static BOOL deskMove(AXUIElementRef w, CGRect frame) {
    // Resize again after crossing display boundaries, then read back the real position.
    deskSet(w, kAXSizeAttribute, kAXValueCGSizeType, &frame.size);
    BOOL ok = deskSet(w, kAXPositionAttribute, kAXValueCGPointType, &frame.origin);
    ok = deskSet(w, kAXSizeAttribute, kAXValueCGSizeType, &frame.size) && ok;
    CGRect after;
    return ok && deskBounds(w, &after) &&
        fabs(after.origin.x-frame.origin.x) <= 3 && fabs(after.origin.y-frame.origin.y) <= 3 &&
        fabs(after.size.width-frame.size.width) <= 3 && fabs(after.size.height-frame.size.height) <= 3;
}

// A document must match by URL. App-only targets require a single documentless window.
// Never change focus, unminimize or request access. Return the original frame for undo.
char *wb_place(const char *raw, const char *handler, int kind, const char *saved) {
    @autoreleasepool {
        @try {
            if (!AXIsProcessTrusted()) return NULL;
            NSURL *target = [NSURL fileURLWithPath:[NSString stringWithUTF8String:raw]];
            NSWorkspace *ws = NSWorkspace.sharedWorkspace;
            NSURL *url = kind==2 ? target : *handler ? [NSURL fileURLWithPath:[NSString stringWithUTF8String:handler]] :
                kind==3 ? [ws URLForApplicationWithBundleIdentifier:@"com.apple.finder"] :
                [ws URLForApplicationToOpenURL:target];
            if (!url) return NULL;
            NSRunningApplication *app = nil;
            for (NSRunningApplication *candidate in ws.runningApplications) {
                if (candidate.terminated || !samePath(candidate.bundleURL,url)) continue;
                if (app) return NULL;
                app = candidate;
            }
            if (!app || app.hidden || app.processIdentifier == getpid() || !instanceOf(app)) return NULL;
            AXUIElementRef owner = AXUIElementCreateApplication(app.processIdentifier);
            AXUIElementSetMessagingTimeout(owner, .18);
            NSArray *windows = deskAttr(owner,kAXWindowsAttribute);
            CFRelease(owner);
            if (![windows isKindOfClass:NSArray.class] || windows.count>20 ||
                (kind==2 && windows.count!=1)) return NULL;
            id match = nil;
            for (id obj in windows) {
                AXUIElementRef w = (__bridge AXUIElementRef)obj;
                AXUIElementSetMessagingTimeout(w,.14);
                id doc = deskAttr(w,kAXDocumentAttribute);
                if (kind==2 ? doc!=nil : !isDocument(doc,target)) continue;
                if (match) return NULL;
                match = obj;
            }
            if (!match) return NULL;
            AXUIElementRef w = (__bridge AXUIElementRef)match;
            Boolean move = false, resize = false;
            CGRect original;
            if (![deskAttr(w,kAXSubroleAttribute) isEqual:(__bridge NSString *)kAXStandardWindowSubrole] ||
                ![deskAttr(w,kAXMinimizedAttribute) isEqual:@NO] ||
                [deskAttr(w,CFSTR("AXFullScreen")) boolValue] ||
                AXUIElementIsAttributeSettable(w,kAXPositionAttribute,&move) || !move ||
                AXUIElementIsAttributeSettable(w,kAXSizeAttribute,&resize) || !resize ||
                !deskBounds(w,&original)) return NULL;
            NSString *instance = [NSString stringWithFormat:@"%@/%lu",instanceOf(app),(unsigned long)CFHash(w)];
            NSArray *screens = deskScreens();
            NSDictionary *source = nil;
            CGFloat maxArea = 0;
            for (NSDictionary *screen in screens) {
                CGRect hit = CGRectIntersection(original,[screen[@"rect"] rectValue]);
                CGFloat area = CGRectIsNull(hit) ? 0 : hit.size.width*hit.size.height;
                if (area > maxArea) { source = screen; maxArea = area; }
            }
            if (!source) return NULL;
            CGRect r = [source[@"rect"] rectValue];
            BOOL fallback = NO;
            if (*saved) {
                NSData *data = [NSData dataWithBytes:saved length:strlen(saved)];
                NSDictionary *f = [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL];
                if (!f || ([f[@"window"] length] && ![f[@"window"] isEqual:instance])) return NULL;
                NSDictionary *dest = nil;
                for (NSDictionary *screen in screens)
                    if ([screen[@"key"] isEqual:f[@"screen"]]) dest=screen;
                fallback = !dest;
                if (!dest) dest = screens.firstObject;
                CGRect ratio = CGRectMake([f[@"x"] doubleValue],[f[@"y"] doubleValue],
                                          [f[@"w"] doubleValue],[f[@"h"] doubleValue]);
                CGRect next = deskFit([dest[@"rect"] rectValue],ratio);
                if (app.terminated || (kind!=2 && !isDocument(deskAttr(w,kAXDocumentAttribute),target))) return NULL;
                if (!deskMove(w,next)) {
                    deskMove(w,original);
                    return NULL;
                }
            }
            NSDictionary *result = @{@"window":instance, @"screen":source[@"key"], @"fallback":@(fallback),
                @"x":@((original.origin.x-r.origin.x)/r.size.width),
                @"y":@((original.origin.y-r.origin.y)/r.size.height),
                @"w":@(original.size.width/r.size.width), @"h":@(original.size.height/r.size.height)};
            NSData *json = [NSJSONSerialization dataWithJSONObject:result options:0 error:NULL];
            return json ? strdup([[[NSString alloc] initWithData:json encoding:NSUTF8StringEncoding] UTF8String]) : NULL;
        } @catch (NSException *e) { return NULL; }
    }
}
