#import <AppKit/AppKit.h>
#import <Security/Security.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>

// The webview receives only success, cancellation or failure.
static NSDictionary *keyQuery(void) {
    return @{(__bridge id)kSecClass:(__bridge id)kSecClassGenericPassword,
             (__bridge id)kSecAttrService:@"com.wanglinwuying.personal-workbench.ai",
             (__bridge id)kSecAttrAccount:@"api.deepseek.com"};
}

int wb_key_edit(bool remove) {
    @autoreleasepool {
        NSAlert *alert = [NSAlert new];
        alert.messageText = remove ? @"移除 DeepSeek 密钥？" : @"保存 DeepSeek API 密钥";
        alert.informativeText = @"仅用于 api.deepseek.com，保存在本机钥匙串。更换或移除后，所有项目的 DeepSeek 授权均需重新确认。";
        NSSecureTextField *field = [[NSSecureTextField alloc] initWithFrame:NSMakeRect(0,0,340,26)];
        if (!remove) {
            alert.accessoryView = field;
            alert.window.initialFirstResponder = field;
        }
        [alert addButtonWithTitle:remove ? @"移除" : @"保存"];
        [alert addButtonWithTitle:@"取消"];
        if ([alert runModal] != NSAlertFirstButtonReturn) return 0;
        if (remove) {
            OSStatus status = SecItemDelete((__bridge CFDictionaryRef)keyQuery());
            return (status == errSecSuccess || status == errSecItemNotFound) ? 1 : -1;
        }
        NSString *value = [field.stringValue stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
        if (value.length < 8 || value.length > 512 || ![value canBeConvertedToEncoding:NSASCIIStringEncoding] ||
            [value rangeOfCharacterFromSet:NSCharacterSet.whitespaceAndNewlineCharacterSet].location != NSNotFound) return -1;
        NSDictionary *attr = @{(__bridge id)kSecValueData:[value dataUsingEncoding:NSUTF8StringEncoding]};
        OSStatus status = SecItemUpdate((__bridge CFDictionaryRef)keyQuery(), (__bridge CFDictionaryRef)attr);
        if (status == errSecItemNotFound) {
            NSMutableDictionary *q = [keyQuery() mutableCopy];
            [q addEntriesFromDictionary:attr];
            status = SecItemAdd((__bridge CFDictionaryRef)q, NULL);
        }
        return status == errSecSuccess ? 1 : -1;
    }
}

char *wb_report_key(void) {
    @autoreleasepool {
        NSMutableDictionary *q = [keyQuery() mutableCopy];
        q[(__bridge id)kSecReturnData] = @YES;
        CFTypeRef item = NULL;
        if (SecItemCopyMatching((__bridge CFDictionaryRef)q, &item) != errSecSuccess) return NULL;
        NSString *key = [[NSString alloc] initWithData:CFBridgingRelease(item) encoding:NSUTF8StringEncoding];
        return key.length ? strdup(key.UTF8String) : NULL;
    }
}

int wb_save_report(const char *body, bool html) {
    @autoreleasepool {
        NSSavePanel *panel = [NSSavePanel savePanel];
        panel.nameFieldStringValue = html ? @"七日作品集.html" : [[NSString stringWithUTF8String:body] hasPrefix:@"# 七日作品集"] ? @"七日作品集.md" : @"工作报告.md";
        panel.allowedContentTypes = html ? @[UTTypeHTML] : @[[UTType typeWithFilenameExtension:@"md"]];
        if ([panel runModal] != NSModalResponseOK) return 0;
        return [[NSString stringWithUTF8String:body] writeToURL:panel.URL atomically:YES encoding:NSUTF8StringEncoding error:NULL] ? 1 : -1;
    }
}
