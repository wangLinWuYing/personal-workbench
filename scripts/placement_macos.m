// Run via scripts/placement_macos.sh. Only the newly built fixture can be targeted.
#import "../src-tauri/native/mac.m"
#include <assert.h>

static NSDictionary *position(NSString *path, NSString *handler, NSDictionary *frame) {
    NSString *json = frame ? [[NSString alloc] initWithData:
        [NSJSONSerialization dataWithJSONObject:frame options:0 error:NULL]
        encoding:NSUTF8StringEncoding] : @"";
    char *raw = wb_place(path.UTF8String, handler.UTF8String, 0, json.UTF8String);
    if (!raw) return nil;
    NSData *bytes = [NSData dataWithBytes:raw length:strlen(raw)];
    wb_free(raw);
    return [NSJSONSerialization JSONObjectWithData:bytes options:0 error:NULL];
}

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc != 2) return 2;
        [NSApplication sharedApplication];
        if (!wb_trusted()) {
            puts("SKIP: existing Accessibility permission unavailable");
            return 77;
        }
        NSString *app = [NSString stringWithUTF8String:argv[1]];
        NSString *path = [app.stringByDeletingLastPathComponent stringByAppendingPathComponent:@"sample.txt"];
        if (![app.lastPathComponent isEqual:@"WorkbenchGeometryFixture.app"] ||
            ![[NSBundle bundleWithPath:app].bundleIdentifier isEqual:@"test.personalworkbench.geometry"]) return 2;
        NSTask *task = [NSTask new];
        task.executableURL = [NSBundle bundleWithPath:app].executableURL;
        task.arguments = @[path];
        if (![task launchAndReturnError:NULL]) return 3;
        dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
            NSDictionary *before = nil;
            for (int n=0;n<30 && !before;n++) {
                [NSThread sleepForTimeInterval:.15];
                before = position(path,app,nil);
            }
            assert(before);
            assert(!position([path stringByAppendingString:@".other"],app,nil));
            NSMutableDictionary *desired = before.mutableCopy;
            desired[@"x"]=@.1; desired[@"y"]=@.15;
            desired[@"w"]=@.55; desired[@"h"]=@.5;
            desired[@"screen"]=@"unplugged";
            desired[@"window"]=@"wrong-instance";
            assert(!position(path,app,desired));
            desired[@"window"]=@"";
            NSDictionary *undo = position(path,app,desired);
            assert([undo[@"fallback"] boolValue]);
            NSDictionary *after = position(path,app,nil);
            for (NSString *k in @[@"x",@"y",@"w",@"h"])
                assert(fabs([after[k] doubleValue]-[desired[k] doubleValue]) < .01);
            assert(position(path,app,undo));
            NSDictionary *restored = position(path,app,nil);
            for (NSString *k in @[@"x",@"y",@"w",@"h"])
                assert(fabs([before[k] doubleValue]-[restored[k] doubleValue]) < .01);
            puts("PASS: real fixture window, unrelated document and stale instance rejected, fallback, move, readback and undo");
            [task terminate];
            exit(0);
        });
        [NSApp run];
    }
}
