// Exercise the private AppKit predicates without launching GUI applications
// or requesting access to other windows.
#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>

// Model denied system permissions only in this test executable.
static int captureChecks = 0;
#define AXIsProcessTrusted() false
#define CGPreflightScreenCaptureAccess() (++captureChecks, false)
#import "mac.m"
#import "center.m"
#undef CGPreflightScreenCaptureAccess
#undef AXIsProcessTrusted
#include <assert.h>
#include <sys/wait.h>
#include <util.h>

// A command-line test runner need not have an NSRunningApplication.
@interface LiveFixture : NSObject
@end
@implementation LiveFixture
- (BOOL)isTerminated { return NO; }
@end

static void checkDeniedPermissions(void) {
    assert(!wb_trusted());
    assert(!wb_place("/tmp/fixture", "", 0, ""));
    CGRect left = CGRectMake(-1440, 30, 1440, 870);
    CGRect primary = CGRectMake(0, 28, 1280, 720);
    CGRect ratio = CGRectMake(0.5, 0, 0.5, 1);
    assert(CGRectEqualToRect(deskFit(left,ratio),CGRectMake(-720,30,720,870)));
    assert(CGRectEqualToRect(deskFit(primary,ratio),CGRectMake(640,28,640,720)));
    assert(CGRectEqualToRect(deskFit(primary,CGRectMake(-.2,.4,1.8,2)),primary));
    for (int i=-20;i<20;i++) {
        CGRect frame = deskFit(left,CGRectMake(i*.2,i*.05,.25,.7));
        assert(CGRectContainsRect(left,frame));
    }
    puts("Window placement, monitor fallback geometry and denied access checks passed");
    NSURL *target = [NSURL fileURLWithPath:@"/tmp/workbench-test.txt"];
    assert(inspect((id)[LiveFixture new], target, NO) == Unknown);
    assert(wb_windows(getpid(), "fixture", 0) == NULL);
    if (@available(macOS 14.0, *)) {
        assert(captureChecks == 1);
    }
    puts("Denied accessibility and screen capture checks passed");
}

static void checkDocuments(void) {
    NSURL *file = [NSURL fileURLWithPath:@"/tmp/设计 A/开工清单.txt"];
    assert(isDocument(file, file));
    assert(isDocument(file.absoluteString, file));
    assert(isDocument(file.path, file));
    assert(!isDocument(@"/tmp/设计 B/开工清单.txt", file));
    assert(!isDocument(@"开工清单.txt", file));
    assert(!isDocument(NSNull.null, file));
    NSURL *url = [NSURL URLWithString:@"http://127.0.0.1:5001/app?id=1#task"];
    assert(isDocument(url.absoluteString, url));
    assert(!isDocument(@"http://127.0.0.1:5002/app?id=1#task", url));
    assert(!isDocument(@"http://127.0.0.1:5001/app?id=2#task", url));
    assert(!isDocument(@"http://127.0.0.1:5001/app?id=1#other", url));
    puts("Document and URL identity checks passed");
}

// Only inspect a short-lived child of this test. Never query the user's Terminal.
static void checkSession(void) {
    struct stat target, elsewhere;
    assert(stat(".", &target) == 0 && stat("/", &elsewhere) == 0);
    int master, signalReady[2], release[2];
    assert(pipe(release) == 0);
    assert(pipe(signalReady) == 0);
    pid_t child = forkpty(&master, NULL, NULL, NULL);
    assert(child >= 0);
    if (child == 0) {
        close(release[1]);
        dup2(release[0], STDIN_FILENO);
        close(signalReady[0]);
        dup2(signalReady[1], STDOUT_FILENO);
        char *const cleanEnv[] = {"PATH=/usr/bin:/bin", NULL};
        execle("/bin/bash", "bash", "--noprofile", "--norc", "-c", "printf R; read -r line", NULL, cleanEnv);
        _exit(1);
    }
    close(release[0]);
    close(signalReady[1]);
    alarm(6);
    char ready;
    assert(read(signalReady[0], &ready, 1) == 1 && ready == 'R');
    close(signalReady[0]);
    TerminalSessions same = {0}, different = {0}, closed = {0};
    checkChildren(getpid(), &target, &same, false);
    checkChildren(getpid(), &elsewhere, &different, false);
    assert(write(release[1], "\n", 1) == 1);
    close(release[1]);
    int status;
    assert(waitpid(child, &status, 0) == child && WIFEXITED(status) && WEXITSTATUS(status) == 0);
    close(master);
    alarm(0);
    checkChildren(getpid(), &target, &closed, false);
    assert(!same.incomplete && same.examined == 1 && same.matched == 1);
    assert(!different.incomplete && different.examined == 1 && different.matched == 0);
    assert(!closed.incomplete && closed.examined == 0 && closed.matched == 0);
    puts("Matching, unrelated and closed terminal session checks passed");
}

int main(void) {
    checkSession();
    @autoreleasepool {
        checkDocuments();
        checkDeniedPermissions();
    }
    return 0;
}
