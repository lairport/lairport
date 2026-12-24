// The source of `Acme`, which has what check-ios-privacy looks for: the imports and one Objective-C
// method name. Build it again on any system with LLVM:
//
//   clang -target arm64-apple-ios16.4 -c app.s -o Acme
.text
.globl _main
_main:
    bl _stat
    bl _mach_absolute_time
    bl "_fstatfs$INODE64"
    // These need no reason: only the start of their names is the same.
    bl _statx_np
    bl _open
    ret

.data
.quad _OBJC_CLASS_$_NSUserDefaults

.section __TEXT,__objc_methname,cstring_literals
.asciz "standardUserDefaults"
.asciz "activeInputModes"
