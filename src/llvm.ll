; Part of every program built with --llvm. See src/llvm.h for what it calls.
declare void @rt_panic(ptr, ptr) #1
declare void @rt_overflow(ptr) #1
declare void @rt_divzero(ptr) #1
declare void @rt_oob(ptr, i64, i64) #1
declare noalias ptr @rt_alloc(i64)
declare void @rt_free(ptr)
declare void @rt_grow(ptr, i64) #2
declare void @rt_reserve(ptr, i64, i64)
declare void @rt_str_reserve(ptr) #2
declare void @rt_put(ptr, ptr, i64)
declare void @rt_str_clone(ptr, ptr)
declare void @rt_str_add(ptr, ptr, ptr)
declare i32 @rt_str_cmp(ptr, ptr)
declare void @rt_quoted(ptr, ptr)
declare void @rt_show_i(ptr, i64)
declare void @rt_show_u(ptr, i64)
declare void @rt_show_f(ptr, double)
declare void @rt_show_f32(ptr, float)
declare void @rt_show_p(ptr, ptr)
declare i64 @rt_hash_bytes(i64, ptr)
declare void @rt_start(ptr, ptr, ptr)
declare void @rt_join(i64)
declare void @rt_par(i64, ptr, ptr)
declare void @rt_chan_retain(ptr)
declare i32 @rt_chan_release(ptr)
declare i32 @rt_chan_take(ptr, ptr)
declare void @rt_chan_free(ptr)
declare void @rt_shared_drop(ptr)
declare void @rt_failed(ptr)
declare i32 @memcmp(ptr, ptr, i64)
declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1)
declare void @llvm.memset.p0.i64(ptr, i8, i64, i1)
declare double @llvm.sqrt.f64(double)
declare double @llvm.floor.f64(double)
declare double @llvm.sin.f64(double)
declare double @llvm.cos.f64(double)
declare double @llvm.pow.f64(double, double)

define internal i64 @hash_mix(i64 %h, i64 %v) #3 {
  %a = xor i64 %h, %v
  %b = mul i64 %a, -7046029254386353131
  %c = lshr i64 %b, 32
  %d = xor i64 %b, %c
  ret i64 %d
}
define internal i1 @same_text(ptr %a, i64 %n, ptr %b, i64 %m) #3 {
  %same = icmp eq i64 %n, %m
  br i1 %same, label %look, label %no
look:
  %c = call i32 @memcmp(ptr %a, ptr %b, i64 %n)
  %r = icmp eq i32 %c, 0
  ret i1 %r
no:
  ret i1 false
}
define internal void @"drop$String"(ptr %a) #3 {
  %cp = getelementptr inbounds i8, ptr %a, i64 16
  %c = load i64, ptr %cp, !tbaa !11
  %static = icmp eq i64 %c, 0
  br i1 %static, label %done, label %free
free:
  %p = load ptr, ptr %a, !tbaa !10
  call void @rt_free(ptr %p)
  br label %done
done:
  ret void
}
define internal void @"clone$String"(ptr %o, ptr %a) #3 {
  call void @rt_str_clone(ptr %o, ptr %a)
  ret void
}
define internal i1 @"eq$String"(ptr %a, ptr %b) #3 {
  %ap = load ptr, ptr %a, !tbaa !10
  %bp = load ptr, ptr %b, !tbaa !10
  %al = getelementptr inbounds i8, ptr %a, i64 8
  %bl = getelementptr inbounds i8, ptr %b, i64 8
  %n = load i64, ptr %al, !tbaa !11
  %m = load i64, ptr %bl, !tbaa !11
  %r = call i1 @same_text(ptr %ap, i64 %n, ptr %bp, i64 %m)
  ret i1 %r
}
define internal void @"show$String"(ptr %o, ptr %a) #3 {
  call void @rt_quoted(ptr %o, ptr %a)
  ret void
}
define internal i64 @"hash$String"(i64 %h, ptr %a) #3 {
  %r = call i64 @rt_hash_bytes(i64 %h, ptr %a)
  ret i64 %r
}
