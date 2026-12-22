package closure

func init() {
	regGoEquals_(
		(*User)(nil),
	)
}

// gcast_I_A is cast_[I[A]].
func gcast_I_A[A comparable](v any) I[A] { return cast_[I[A]](v) }

func icast_I_string(v any) I[string] { return cast_[I[string]](v) }

func tc_I_A_[A comparable]() *tconv_[I[A]] { return &tconv_[I[A]]{gcast_I_A[A]} }

func tc_p_C_N__E_[A comparable]() *tconv_[*C[A]] { return &tconv_[*C[A]]{to_C[A]} }
