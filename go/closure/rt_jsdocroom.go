package closure

// jsdocRoom_ holds the objects that read a JSDoc comment (post-flip). An IRFactory is done with the
// parser of one comment before it makes the next one, so one parser, one token stream and one map of
// properties serve all comments of a file: what is kept of a comment is its JSDocInfo.
type jsdocRoom_ struct {
	stream  JsDocTokenStream
	parser  JsDocInfoParser
	builder JSDocInfo_Builder
}

// newStream is new JsDocTokenStream(sourceString, lineno, initCharno).
func (r *jsdocRoom_) newStream(sourceString string, lineno int32, initCharno int32) *JsDocTokenStream {
	r.stream = JsDocTokenStream{}
	r.stream.zero_JsDocTokenStream()
	r.stream.init_JsDocTokenStream_String_int_int(sourceString, lineno, initCharno)
	return &r.stream
}

// newParser is new JsDocInfoParser(...).
func (r *jsdocRoom_) newParser(stream *JsDocTokenStream, comment string, commentPosition int32, templateNode Node, config *Config, jsDocSourceKind JsDocInfoParser_JsDocSourceKind, errorReporter ErrorReporter_rhino) *JsDocInfoParser {
	props := r.builder.props
	if props != nil {
		props.Clear()
	}
	r.builder = JSDocInfo_Builder{props: props}
	r.builder.init_JSDocInfo_Builder()
	r.parser = JsDocInfoParser{jsdocBuilder: &r.builder}
	r.parser.init_JsDocInfoParser(stream, comment, commentPosition, templateNode, config, jsDocSourceKind, errorReporter)
	return &r.parser
}
