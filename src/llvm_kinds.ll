; Attributes, and which kinds of memory can never be the same. Without those,
; every store into a list could change its length, and no loop over it could be
; vectorised.
attributes #0 = { nounwind }
attributes #1 = { cold noreturn nounwind }
attributes #2 = { cold nounwind }
attributes #3 = { alwaysinline nounwind }
!0 = !{!"branch_weights", i32 1, i32 1000000}
!1 = !{!"vow"}
!9 = !{}
!2 = !{!"list pointer", !1, i64 0}
!3 = !{!"list length", !1, i64 0}
!10 = !{!2, !2, i64 0}
!11 = !{!3, !3, i64 0}
