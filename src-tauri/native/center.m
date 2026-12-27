#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <CommonCrypto/CommonDigest.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
#include <libproc.h>
#include <mach/mach.h>
#include <sys/stat.h>
#include <sys/sysctl.h>

static char *json(id obj) {
    NSData *data = [NSJSONSerialization dataWithJSONObject:obj options:0 error:NULL];
    return data ? strndup(data.bytes, data.length) : NULL;
}

static NSString *birth(pid_t pid) {
    struct proc_bsdinfo b = {0};
    if (pid <= 1 || pid == getpid() ||
        proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &b, sizeof b) != sizeof b || b.pbi_uid != getuid())
        return nil;
    return [NSString stringWithFormat:@"%d:%llu:%llu", pid, b.pbi_start_tvsec, b.pbi_start_tvusec];
}

// Never copy arguments or environment variables into application state.
// Include argv (not the following environment) in the identity of a listener.
static NSString *argumentsDigest(pid_t pid) {
    int mib[] = {CTL_KERN, KERN_PROCARGS2, pid};
    size_t length = 1024 * 1024;
    NSMutableData *buf = [NSMutableData dataWithLength:length];
    if (sysctl(mib, 3, buf.mutableBytes, &length, NULL, 0) || length <= sizeof(int))
        return nil;
    int count = *(int *)buf.bytes;
    if (count <= 0 || count > 65536)
        return nil;
    const char *p = (char *)buf.bytes + sizeof(int), *end = (char *)buf.bytes + length;
    while (p < end && *p)
        p++;
    while (p < end && !*p)
        p++;
    const char *first = p;
    while (count--) {
        while (p < end && *p)
            p++;
        if (p >= end)
            return nil;
        p++;
    }
    unsigned char bytes[CC_SHA256_DIGEST_LENGTH];
    CC_SHA256(first, (CC_LONG)(p - first), bytes);
    return [[NSData dataWithBytes:bytes length:sizeof bytes] base64EncodedStringWithOptions:0];
}

char *wb_process(int pid, bool listener) {
    @autoreleasepool {
        NSString *token = birth(pid);
        char path[PROC_PIDPATHINFO_MAXSIZE] = {0};
        if (!token || !proc_pidpath(pid, path, sizeof path))
            return NULL;
        NSString *exe = [NSString stringWithUTF8String:path];
        if (!exe)
            return NULL;
        struct proc_taskinfo info = {0};
        struct proc_vnodepathinfo dirs = {0};
        struct stat st;
        NSString *stamp = stat(path, &st) == 0 ? [NSString stringWithFormat:@"%llu:%ld:%ld", st.st_ino,
                                                                            st.st_mtimespec.tv_sec,
                                                                            st.st_mtimespec.tv_nsec]
                                               : @"";
        NSMutableDictionary *d = [@{@"token" : token, @"exe" : exe, @"stamp" : stamp} mutableCopy];
        if (proc_pidinfo(pid, PROC_PIDTASKINFO, 0, &info, sizeof info) == sizeof info) {
            d[@"rss"] = @(info.pti_resident_size);
            d[@"ns"] = @(info.pti_total_user + info.pti_total_system);
        }
        if (listener) {
            if (proc_pidinfo(pid, PROC_PIDVNODEPATHINFO, 0, &dirs, sizeof dirs) == sizeof dirs)
                d[@"cwd"] = [NSString stringWithUTF8String:dirs.pvi_cdir.vip_path];
            d[@"digest"] = argumentsDigest(pid);
        }
        return [birth(pid) isEqualToString:token] ? json(d) : NULL;
    }
}

char *wb_host(void) {
    @autoreleasepool {
        host_cpu_load_info_data_t cpu;
        vm_statistics64_data_t mem;
        mach_msg_type_number_t n = HOST_CPU_LOAD_INFO_COUNT, m = HOST_VM_INFO64_COUNT;
        mach_port_t host = mach_host_self();
        NSMutableDictionary *d = [NSMutableDictionary dictionary];
        if (host_statistics(host, HOST_CPU_LOAD_INFO, (host_info_t)&cpu, &n) == KERN_SUCCESS) {
            uint64_t sum = 0;
            for (int i = 0; i < CPU_STATE_MAX; i++)
                sum += cpu.cpu_ticks[i];
            d[@"total"] = @(sum);
            d[@"idle"] = @(cpu.cpu_ticks[CPU_STATE_IDLE]);
        }
        d[@"capacity"] = @(NSProcessInfo.processInfo.physicalMemory);
        if (host_statistics64(host, HOST_VM_INFO64, (host_info64_t)&mem, &m) == KERN_SUCCESS)
            d[@"used"] = @(((uint64_t)mem.active_count + mem.wire_count + mem.compressor_page_count) *
                           vm_kernel_page_size);
        mach_port_deallocate(mach_task_self(), host);
        return json(d);
    }
}

char *wb_running(void) {
    @autoreleasepool {
        NSMutableArray *list = [NSMutableArray array];
        if (!NSApp) return json(list);
        dispatch_sync(dispatch_get_main_queue(), ^{
          for (NSRunningApplication *app in NSWorkspace.sharedWorkspace.runningApplications) {
              NSString *path = app.bundleURL.URLByResolvingSymlinksInPath.path;
              if (app.terminated || app.processIdentifier <= 1 || app.processIdentifier == getpid() ||
                  ![path.pathExtension.lowercaseString isEqual:@"app"] ||
                  app.activationPolicy == NSApplicationActivationPolicyProhibited ||
                  [path containsString:@".app/Contents/"] || [path hasPrefix:@"/System/Library/"])
                  continue;
              BOOL resident = app.activationPolicy == NSApplicationActivationPolicyAccessory;
              if (resident &&
                  ([path hasPrefix:@"/System/"] || [app.bundleIdentifier hasPrefix:@"com.apple."]))
                  continue;
              [list addObject:@{
                  @"name" : app.localizedName ?: path.lastPathComponent,
                  @"path" : path,
                  @"pid" : @(app.processIdentifier),
                  @"resident" : @(resident)
              }];
          }
        });
        return json(list);
    }
}

// Called only after a fresh backend scan and grant check. No force-quit fallback.
bool wb_control(int pid, const char *instance, bool app, bool wake) {
    @autoreleasepool {
        NSString *expected = [NSString stringWithUTF8String:instance];
        if (![birth(pid) isEqual:expected])
            return false;
        if (!app)
            return !wake && kill(pid, SIGTERM) == 0;
        __block BOOL accepted = NO;
        dispatch_sync(dispatch_get_main_queue(), ^{
          NSRunningApplication *target =
              [NSRunningApplication runningApplicationWithProcessIdentifier:pid];
          if (!target || ![birth(pid) isEqual:expected])
              return;
          if (wake) {
              if (@available(macOS 14.0, *))
                  [NSApp yieldActivationToApplication:target];
              accepted = [target activateWithOptions:0];
          } else
              accepted = [target terminate];
        });
        return accepted;
    }
}
static NSArray *windowsFor(pid_t pid, NSString *expected) API_AVAILABLE(macos(14.0)) {
    if (!CGPreflightScreenCaptureAccess() || ![birth(pid) isEqual:expected])
        return nil;
    dispatch_semaphore_t ready = dispatch_semaphore_create(0);
    __block NSArray *windows = nil;
    [SCShareableContent
        getShareableContentExcludingDesktopWindows:YES
                               onScreenWindowsOnly:YES
                                 completionHandler:^(SCShareableContent *content, NSError *error) {
                                   NSMutableArray *result = [NSMutableArray array];
                                   for (SCWindow *win in content.windows) {
                                       if (win.owningApplication.processID == pid &&
                                           win.windowLayer == 0 && win.frame.size.width > 40 &&
                                           win.frame.size.height > 40)
                                           [result addObject:win];
                                   }
                                   if (!error)
                                       windows = result;
                                   dispatch_semaphore_signal(ready);
                                 }];
    if (dispatch_semaphore_wait(ready, dispatch_time(DISPATCH_TIME_NOW, 3 * NSEC_PER_SEC)))
        return nil;
    return [birth(pid) isEqual:expected] ? windows : nil;
}

static id attr(AXUIElementRef element, CFStringRef key) {
    CFTypeRef value = NULL;
    AXUIElementCopyAttributeValue(element, key, &value);
    return CFBridgingRelease(value);
}
static BOOL raiseWindow(SCWindow *window, NSString *expected) API_AVAILABLE(macos(14.0)) {
    pid_t pid = window.owningApplication.processID;
    if (!AXIsProcessTrusted() || ![birth(pid) isEqual:expected])
        return NO;
    AXUIElementRef app = AXUIElementCreateApplication(pid);
    AXUIElementSetMessagingTimeout(app, 0.4);
    NSArray *items = attr(app, kAXWindowsAttribute);
    CFRelease(app);
    id match = nil;
    for (id item in items) {
        AXUIElementRef target = (__bridge AXUIElementRef)item;
        id origin = attr(target, kAXPositionAttribute);
        id size = attr(target, kAXSizeAttribute);
        CGRect frame;
        if (!origin || !size || CFGetTypeID((__bridge CFTypeRef)origin) != AXValueGetTypeID() ||
            CFGetTypeID((__bridge CFTypeRef)size) != AXValueGetTypeID())
            continue;
        if (!AXValueGetValue((__bridge AXValueRef)origin, kAXValueCGPointType, &frame.origin) ||
            !AXValueGetValue((__bridge AXValueRef)size, kAXValueCGSizeType, &frame.size) ||
            !CGRectEqualToRect(frame, window.frame))
            continue;
        if (window.title.length && ![attr(target, kAXTitleAttribute) isEqual:window.title])
            continue;
        if (match)
            return NO;
        match = item;
    }
    if (!match || !wb_control(pid, expected.UTF8String, true, true))
        return NO;
    return AXUIElementPerformAction((__bridge AXUIElementRef)match, kAXRaiseAction) == kAXErrorSuccess;
}

// Capture only an explicitly selected application's visible windows, on demand.
char *wb_windows(int pid, const char *instance, unsigned int selected) {
    @autoreleasepool {
        if (@available(macOS 14.0, *)) {
            NSString *expected = [NSString stringWithUTF8String:instance];
            NSArray *windows = windowsFor(pid, expected);
            if (!windows)
                return NULL;
            NSMutableArray *previews = [NSMutableArray array];
            for (SCWindow *window in windows) {
                if (selected) {
                    if (window.windowID == selected)
                        return raiseWindow(window, expected) ? json(@[]) : NULL;
                    continue;
                }
                SCContentFilter *filter =
                    [[SCContentFilter alloc] initWithDesktopIndependentWindow:window];
                SCStreamConfiguration *config = [SCStreamConfiguration new];
                CGFloat scale = MIN(480 / window.frame.size.width, 300 / window.frame.size.height);
                config.width = MAX(1, round(window.frame.size.width * scale));
                config.height = MAX(1, round(window.frame.size.height * scale));
                config.showsCursor = NO;
                config.ignoreShadowsSingleWindow = YES;
                dispatch_semaphore_t done = dispatch_semaphore_create(0);
                __block NSString *image = nil;
                [SCScreenshotManager
                    captureImageWithFilter:filter
                             configuration:config
                         completionHandler:^(CGImageRef frame, NSError *error) {
                           if (frame && !error) {
                               NSBitmapImageRep *rep = [[NSBitmapImageRep alloc] initWithCGImage:frame];
                               NSData *data = [rep representationUsingType:NSBitmapImageFileTypePNG
                                                                properties:@{}];
                               if (data.length)
                                   image = [@"data:image/png;base64,"
                                       stringByAppendingString:[data base64EncodedStringWithOptions:0]];
                           }
                           dispatch_semaphore_signal(done);
                         }];
                if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 2 * NSEC_PER_SEC)))
                    break;
                if (image)
                    [previews addObject:@{
                        @"id" : @(window.windowID),
                        @"image" : image,
                        @"title" : window.title ?: @""
                    }];
                if (previews.count == 6)
                    break;
            }
            return selected || ![birth(pid) isEqual:expected] ? NULL : json(previews);
        }
        return NULL;
    }
}
