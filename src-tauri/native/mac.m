// AppKit bridge. Picker and screen geometry use the main thread. All responses are
// copied; no AppKit ownership or native window data crosses the FFI boundary.
#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#import "terminal.h"

void wb_free(char *value) { free(value); }

bool wb_open_suite(const char *url) {
    @autoreleasepool {
        NSURL *target = [NSURL URLWithString:[NSString stringWithUTF8String:url]];
        NSWorkspace *workspace = NSWorkspace.sharedWorkspace;
        return target && [workspace URLForApplicationToOpenURL:target] && [workspace openURL:target];
    }
}

void wb_post_project_activated(const char *project_id, const char *project_name, const char *root_path) {
    @autoreleasepool {
        NSString *pid = project_id ? [NSString stringWithUTF8String:project_id] : @"";
        NSString *pname = project_name ? [NSString stringWithUTF8String:project_name] : @"";
        NSString *rpath = root_path ? [NSString stringWithUTF8String:root_path] : @"";
        if (!pname.length) {
            return;
        }
        NSDictionary *info = @{
            @"projectId" : pid,
            @"projectName" : pname,
            @"rootPath" : rpath,
            @"source" : @"PersonalWorkbench"
        };
        [NSDistributedNotificationCenter.defaultCenter
            postNotificationName:@"com.wanglinwuying.suite.project.activated"
                          object:nil
                        userInfo:info
              deliverImmediately:YES];
    }
}

void wb_post_appearance_changed(const char *mode) {
    @autoreleasepool {
        if (!mode) return;
        NSString *m = [NSString stringWithUTF8String:mode];
        if (!([m isEqualToString:@"system"] || [m isEqualToString:@"light"] || [m isEqualToString:@"dark"])) {
            return;
        }
        [NSDistributedNotificationCenter.defaultCenter
            postNotificationName:@"com.wanglinwuying.suite.appearance.changed"
                          object:nil
                        userInfo:@{ @"mode" : m, @"source" : @"PersonalWorkbench" }
              deliverImmediately:YES];
    }
}

void wb_observe_suite_appearance(void (*callback)(const char *mode)) {
    static id appearanceObserver = nil;
    if (!callback || appearanceObserver) return;
    appearanceObserver = [NSDistributedNotificationCenter.defaultCenter
        addObserverForName:@"com.wanglinwuying.suite.appearance.changed"
                    object:nil
                     queue:NSOperationQueue.mainQueue
                usingBlock:^(NSNotification *note) {
                    NSString *source = note.userInfo[@"source"];
                    if ([source isKindOfClass:NSString.class] && [source isEqualToString:@"PersonalWorkbench"]) {
                        return;
                    }
                    NSString *mode = note.userInfo[@"mode"];
                    if ([mode isKindOfClass:NSString.class] &&
                        ([mode isEqualToString:@"system"] || [mode isEqualToString:@"light"] || [mode isEqualToString:@"dark"])) {
                        callback(mode.UTF8String);
                    }
                }];
}

char *wb_choose(int kind) {
    @autoreleasepool {
        NSOpenPanel *panel = [NSOpenPanel openPanel];
        panel.allowsMultipleSelection = NO;
        panel.canCreateDirectories = (kind == 0);
        panel.resolvesAliases = YES;
        panel.treatsFilePackagesAsDirectories = NO;
        panel.prompt = @"选择";
        if (kind == 2) {
            panel.allowedContentTypes = @[ UTTypeApplicationBundle ];
            panel.directoryURL = [NSURL fileURLWithPath:@"/Applications" isDirectory:YES];
            panel.message = @"选择要使用的应用";
        } else if (kind == 0) {
            panel.message = @"选择文件夹";
        } else {
            panel.message = kind == 3 ? @"选择工程文件、工程包或目录" : @"选择文件或工程包";
        }
        panel.canChooseDirectories = (kind == 0 || kind == 3);
        panel.canChooseFiles = (kind != 0);
        if ([panel runModal] != NSModalResponseOK || !panel.URL.path.UTF8String)
            return NULL;
        return strdup(panel.URL.path.UTF8String);
    }
}

bool wb_trusted(void) { return AXIsProcessTrusted(); }

static char *result(NSString *status, NSString *message, NSString *instance, BOOL canConfirm) {
    NSDictionary *reply = @{
        @"status" : status,
        @"message" : message,
        @"instance" : instance ?: NSNull.null,
        @"canConfirm" : @(canConfirm)
    };
    NSData *data = [NSJSONSerialization dataWithJSONObject:reply options:0 error:NULL];
    if (!data)
        return NULL;
    return strndup(data.bytes, data.length);
}

static char *failed(NSString *message) { return result(@"failed", message, nil, NO); }

static NSString *instanceOf(NSRunningApplication *app) {
    if (!app || app.terminated || app.processIdentifier <= 0)
        return nil;
    return [NSString
        stringWithFormat:@"%d-%.6f", app.processIdentifier, app.launchDate.timeIntervalSince1970];
}

static BOOL samePath(NSURL *a, NSURL *b) {
    if (!a.isFileURL || !b.isFileURL)
        return NO;
    return [a.URLByResolvingSymlinksInPath.URLByStandardizingPath.path
        isEqualToString:b.URLByResolvingSymlinksInPath.URLByStandardizingPath.path];
}

static NSRunningApplication *runningAt(NSURL *url) {
    for (NSRunningApplication *app in NSWorkspace.sharedWorkspace.runningApplications) {
        if (!app.terminated && samePath(app.bundleURL, url))
            return app;
    }
    return nil;
}

static BOOL activate(NSRunningApplication *app) {
    if (app.active)
        return YES;
    __block BOOL accepted = NO;
    dispatch_sync(dispatch_get_main_queue(), ^{
        if (@available(macOS 14.0, *))
            [NSApp yieldActivationToApplication:app];
        accepted = [app activateWithOptions:0];
    });
    return accepted;
}

// Without pre-existing Accessibility consent no windows are inspected. In
// particular, never derive an identity from a title, basename, or application PID.
typedef NS_ENUM(int, Match) { Unknown, Missing, Matched, CouldNotRaise };

static BOOL isDocument(id value, NSURL *target) {
    NSURL *document = nil;
    if ([value isKindOfClass:NSURL.class])
        document = value;
    if ([value isKindOfClass:NSString.class]) {
        NSString *s = value;
        document = s.isAbsolutePath ? [NSURL fileURLWithPath:s] : [NSURL URLWithString:s];
    }
    if (!document)
        return NO;
    if (target.isFileURL)
        return samePath(document, target);
    return [document.absoluteString isEqualToString:target.absoluteString];
}

static Match inspect(NSRunningApplication *app, NSURL *target, BOOL raise) {
    if (app == nil || app.terminated)
        return Missing;
    if (!AXIsProcessTrusted())
        return Unknown;
    AXUIElementRef owner = AXUIElementCreateApplication(app.processIdentifier);
    AXUIElementSetMessagingTimeout(owner, 0.15);
    CFTypeRef raw = NULL;
    AXError e = AXUIElementCopyAttributeValue(owner, kAXWindowsAttribute, &raw);
    CFRelease(owner);
    if (e != kAXErrorSuccess || !raw)
        return Unknown;
    NSArray *windows = CFBridgingRelease(raw);
    if (![windows isKindOfClass:NSArray.class])
        return Unknown;
    if (!windows.count)
        return Missing;
    // Background tabs and opaque workspaces can hide documents. A mismatch
    // is not proof of absence, even when every visible title is different.
    CFAbsoluteTime until = CFAbsoluteTimeGetCurrent() + 0.45;
    for (id object in windows) {
        if (CFAbsoluteTimeGetCurrent() > until)
            break;
        AXUIElementRef window = (__bridge AXUIElementRef)object;
        AXUIElementSetMessagingTimeout(window, 0.12);
        CFTypeRef doc = NULL;
        if (AXUIElementCopyAttributeValue(window, kAXDocumentAttribute, &doc) != kAXErrorSuccess || !doc)
            continue;
        id value = CFBridgingRelease(doc);
        if (!isDocument(value, target))
            continue;
        if (!raise)
            return Matched;
        AXUIElementSetAttributeValue(window, kAXMinimizedAttribute, kCFBooleanFalse);
        if (!activate(app))
            return CouldNotRaise;
        return AXUIElementPerformAction(window, kAXRaiseAction) == kAXErrorSuccess ? Matched
                                                                                   : CouldNotRaise;
    }
    return Unknown;
}

// Read-only. Never raise a window or request permission during ticket preview.
int wb_presence(const char *raw, const char *handler, int kind) {
    @autoreleasepool {
        @try {
            NSString *path=[NSString stringWithUTF8String:raw];
            NSURL *target=kind==1 ? [NSURL URLWithString:path] : [NSURL fileURLWithPath:path];
            NSWorkspace *ws=NSWorkspace.sharedWorkspace;
            NSURL *url=kind==2 ? target : *handler ? [NSURL fileURLWithPath:[NSString stringWithUTF8String:handler]] :
                kind==3 ? [ws URLForApplicationWithBundleIdentifier:@"com.apple.finder"] :
                [ws URLForApplicationToOpenURL:target];
            if (!url || !target) return Unknown;
            NSRunningApplication *running=runningAt(url);
            if (!running) return Missing;
            return kind==2 ? Matched : inspect(running,target,NO);
        } @catch (NSException *exception) {return Unknown;}
    }
}

static char *launch(NSString *path, NSString *handler, int kind, NSString *previous, BOOL force) {
    if (NSThread.isMainThread)
        return failed(@"系统启动操作必须在后台执行");
    NSWorkspace *ws = NSWorkspace.sharedWorkspace;
    BOOL onlyApp = kind == 2;
    NSURL *target = kind == 1 ? [NSURL URLWithString:path] : [NSURL fileURLWithPath:path];
    if (!target)
        return failed(@"目标无效，请重新选择");
    NSURL *appURL = onlyApp ? target : nil;
    if (!onlyApp) {
        if (handler.length)
            appURL = [NSURL fileURLWithPath:handler];
        else if (kind == 3)
            appURL = [ws URLForApplicationWithBundleIdentifier:@"com.apple.finder"];
        else
            appURL = [ws URLForApplicationToOpenURL:target];
    }
    if (!appURL)
        return failed(@"没有合适的应用，请指定打开方式");
    NSString *bundle = [NSBundle bundleWithURL:appURL].bundleIdentifier;
    if ([bundle isEqualToString:NSBundle.mainBundle.bundleIdentifier]) {
        return failed(@"不能把工作台自身设为启动目标");
    }
    if (!onlyApp &&
        ([bundle isEqualToString:@"com.apple.Terminal"] ||
         [bundle isEqualToString:@"com.googlecode.iterm2"]) &&
        (!target.isFileURL || !target.hasDirectoryPath)) {
        return failed(@"终端仅支持打开目录");
    }
    BOOL terminal =
        !onlyApp && [bundle isEqualToString:@"com.apple.Terminal"] &&
        samePath(appURL, [NSURL fileURLWithPath:@"/System/Applications/Utilities/Terminal.app"]);
    NSRunningApplication *running = runningAt(appURL);
    NSString *identity = instanceOf(running);
    if (running && onlyApp && !force) {
        if (activate(running))
            return result(@"reused", @"已激活正在运行的应用", identity, NO);
        return result(@"unknown", @"应用正在运行，未确认是否切到前台", identity, YES);
    }
    if (running && !force) {
        Match state = inspect(running, target, YES);
        if (state == Matched)
            return result(@"reused", @"已定位并切回目标窗口", identity, NO);
        if (state == CouldNotRaise)
            return result(@"unknown", @"已定位目标，请手动切到该窗口", identity, YES);
        if (terminal) {
            TerminalSessions sessions = sessionsAt(running, target);
            if (sessions.matched) {
                BOOL focused = activate(running);
                if (focused && sessions.examined == 1 && !sessions.incomplete)
                    return result(@"reused", @"已复用工作目录一致的终端会话", identity, NO);
                return result(@"reused", @"已有相同工作目录的会话，请在终端中选择对应标签页", identity,
                              NO);
            }
            if (!sessions.incomplete)
                state = Missing;
        }
        if (state == Unknown && [previous isEqualToString:identity]) {
            return result(@"unknown", @"本次运行中已请求过，未重复打开。若窗口已关闭，可手动打开",
                          identity, YES);
        }
    }
    NSWorkspaceOpenConfiguration *cfg = NSWorkspaceOpenConfiguration.configuration;
    cfg.activates = YES;
    cfg.createsNewApplicationInstance = NO;
    cfg.allowsRunningApplicationSubstitution = NO;
    cfg.promptsUserIfNeeded = NO;
    dispatch_semaphore_t signal = dispatch_semaphore_create(0);
    __block NSRunningApplication *opened = nil;
    __block NSError *error = nil;
    void (^completion)(NSRunningApplication *, NSError *) = ^(NSRunningApplication *item, NSError *err) {
        opened = item;
        error = err;
        dispatch_semaphore_signal(signal);
    };
    if (onlyApp)
        [ws openApplicationAtURL:appURL configuration:cfg completionHandler:completion];
    else
        [ws openURLs:@[ target ]
            withApplicationAtURL:appURL
                   configuration:cfg
               completionHandler:completion];
    if (dispatch_semaphore_wait(signal, dispatch_time(DISPATCH_TIME_NOW, 12 * NSEC_PER_SEC))) {
        return result(@"unknown", @"系统响应超时，请检查目标后再决定是否手动打开", identity, NO);
    }
    if (error || !opened) {
        NSString *info = error
                             ? [NSString stringWithFormat:@"系统未能打开，请检查应用、文件及权限（%ld）",
                                                          (long)error.code]
                             : @"系统未找到可打开此目标的应用";
        return failed(info);
    }
    NSString *receipt = instanceOf(opened);
    if (onlyApp && receipt)
        return result(@"opened", @"应用已运行", receipt, NO);
    if (terminal && receipt) {
        for (int i = 0; i < 14; i++) {
            if (sessionsAt(opened, target).matched)
                return result(@"opened", @"已核对终端会话的工作目录", receipt, NO);
            [NSThread sleepForTimeInterval:0.08];
        }
    }
    if (AXIsProcessTrusted() && receipt && !onlyApp) {
        for (int i = 0; i < 4; i++) {
            if (inspect(opened, target, NO) == Matched) {
                return result(@"opened", @"已确认目标窗口", receipt, NO);
            }
            [NSThread sleepForTimeInterval:0.09];
        }
    }
    return result(@"unknown", @"已请求打开，系统未确认具体目标。核对后可确认", receipt, YES);
}

char *wb_open(const char *path, const char *handler, int kind, const char *previous, bool force) {
    @autoreleasepool {
        @try {
            return launch([NSString stringWithUTF8String:path], [NSString stringWithUTF8String:handler],
                          kind, [NSString stringWithUTF8String:previous], force);
        } @catch (NSException *exception) {
            return failed(@"系统无法处理这个目标，请核对后重试");
        }
    }
}
#import <ImageIO/ImageIO.h>

static char *pngURL(NSBitmapImageRep *rep) {
    NSData *data = [rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
    if (!data.length)
        return NULL;
    return strdup(
        [@"data:image/png;base64," stringByAppendingString:[data base64EncodedStringWithOptions:0]]
            .UTF8String);
}

char *wb_thumbnail(const char *path, int edge) {
    @autoreleasepool {
        @try {
            NSURL *url = [NSURL fileURLWithPath:[NSString stringWithUTF8String:path]];
            if (edge == 0) {
                NSImage *icon = [NSWorkspace.sharedWorkspace iconForFile:url.path];
                NSRect rect = NSMakeRect(0, 0, 96, 96);
                CGImageRef image = [icon CGImageForProposedRect:&rect context:nil hints:nil];
                if (!image)
                    return NULL;
                return pngURL([[NSBitmapImageRep alloc] initWithCGImage:image]);
            }
            CGImageSourceRef source = CGImageSourceCreateWithURL((__bridge CFURLRef)url, NULL);
            if (!source)
                return NULL;
            NSDictionary *options = @{
                (__bridge NSString *)kCGImageSourceCreateThumbnailFromImageAlways : @YES,
                (__bridge NSString *)kCGImageSourceCreateThumbnailWithTransform : @YES,
                (__bridge NSString *)kCGImageSourceThumbnailMaxPixelSize : @(edge)
            };
            CGImageRef image =
                CGImageSourceCreateThumbnailAtIndex(source, 0, (__bridge CFDictionaryRef)options);
            CFRelease(source);
            if (!image)
                return NULL;
            NSBitmapImageRep *bitmap = [[NSBitmapImageRep alloc] initWithCGImage:image];
            CGImageRelease(image);
            return pngURL(bitmap);
        } @catch (NSException *exception) {
            return NULL;
        }
    }
}

void wb_reveal(const char *path) {
    @autoreleasepool {
        NSURL *url = [NSURL fileURLWithPath:[NSString stringWithUTF8String:path]];
        dispatch_async(dispatch_get_main_queue(), ^{
            [NSWorkspace.sharedWorkspace activateFileViewerSelectingURLs:@[ url ]];
        });
    }
}

#import "placement.h"
