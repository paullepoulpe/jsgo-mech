package closure

import "unsafe"

// parseTreeSelf_ is a parse tree as its class: each class has a type of its own, and its ParseTree is its
// first field, so the object needs no reference to itself (post-flip).
func parseTreeSelf_(this *ParseTree) any {
	p := unsafe.Pointer(this)
	switch this.type__ {
	case ParseTreeType_ARGUMENT_LIST:
		return (*ArgumentListTree)(p)
	case ParseTreeType_ARRAY_LITERAL_EXPRESSION:
		return (*ArrayLiteralExpressionTree)(p)
	case ParseTreeType_ARRAY_PATTERN:
		return (*ArrayPatternTree)(p)
	case ParseTreeType_AWAIT_EXPRESSION:
		return (*AwaitExpressionTree)(p)
	case ParseTreeType_BINARY_OPERATOR:
		return (*BinaryOperatorTree)(p)
	case ParseTreeType_BLOCK:
		return (*BlockTree)(p)
	case ParseTreeType_BREAK_STATEMENT:
		return (*BreakStatementTree)(p)
	case ParseTreeType_CALL_EXPRESSION:
		return (*CallExpressionTree)(p)
	case ParseTreeType_CASE_CLAUSE:
		return (*CaseClauseTree)(p)
	case ParseTreeType_CATCH:
		return (*CatchTree)(p)
	case ParseTreeType_CLASS_DECLARATION:
		return (*ClassDeclarationTree)(p)
	case ParseTreeType_COMMA_EXPRESSION:
		return (*CommaExpressionTree)(p)
	case ParseTreeType_COMPUTED_PROPERTY_DEFINITION:
		return (*ComputedPropertyDefinitionTree)(p)
	case ParseTreeType_COMPUTED_PROPERTY_FIELD:
		return (*ComputedPropertyFieldTree)(p)
	case ParseTreeType_COMPUTED_PROPERTY_GETTER:
		return (*ComputedPropertyGetterTree)(p)
	case ParseTreeType_COMPUTED_PROPERTY_METHOD:
		return (*ComputedPropertyMethodTree)(p)
	case ParseTreeType_COMPUTED_PROPERTY_SETTER:
		return (*ComputedPropertySetterTree)(p)
	case ParseTreeType_CONDITIONAL_EXPRESSION:
		return (*ConditionalExpressionTree)(p)
	case ParseTreeType_CONTINUE_STATEMENT:
		return (*ContinueStatementTree)(p)
	case ParseTreeType_DEBUGGER_STATEMENT:
		return (*DebuggerStatementTree)(p)
	case ParseTreeType_DEFAULT_CLAUSE:
		return (*DefaultClauseTree)(p)
	case ParseTreeType_DEFAULT_PARAMETER:
		return (*DefaultParameterTree)(p)
	case ParseTreeType_DO_WHILE_STATEMENT:
		return (*DoWhileStatementTree)(p)
	case ParseTreeType_DYNAMIC_IMPORT_EXPRESSION:
		return (*DynamicImportTree)(p)
	case ParseTreeType_EMPTY_STATEMENT:
		return (*EmptyStatementTree)(p)
	case ParseTreeType_EXPORT_DECLARATION:
		return (*ExportDeclarationTree)(p)
	case ParseTreeType_EXPORT_SPECIFIER:
		return (*ExportSpecifierTree)(p)
	case ParseTreeType_EXPRESSION_STATEMENT:
		return (*ExpressionStatementTree)(p)
	case ParseTreeType_FIELD_DECLARATION:
		return (*FieldDeclarationTree)(p)
	case ParseTreeType_FINALLY:
		return (*FinallyTree)(p)
	case ParseTreeType_FORMAL_PARAMETER_LIST:
		return (*FormalParameterListTree)(p)
	case ParseTreeType_FOR_AWAIT_OF_STATEMENT:
		return (*ForAwaitOfStatementTree)(p)
	case ParseTreeType_FOR_IN_STATEMENT:
		return (*ForInStatementTree)(p)
	case ParseTreeType_FOR_OF_STATEMENT:
		return (*ForOfStatementTree)(p)
	case ParseTreeType_FOR_STATEMENT:
		return (*ForStatementTree)(p)
	case ParseTreeType_FUNCTION_DECLARATION:
		return (*FunctionDeclarationTree)(p)
	case ParseTreeType_GET_ACCESSOR:
		return (*GetAccessorTree)(p)
	case ParseTreeType_IDENTIFIER_EXPRESSION:
		return (*IdentifierExpressionTree)(p)
	case ParseTreeType_IF_STATEMENT:
		return (*IfStatementTree)(p)
	case ParseTreeType_IMPORT_DECLARATION:
		return (*ImportDeclarationTree)(p)
	case ParseTreeType_IMPORT_META_EXPRESSION:
		return (*ImportMetaExpressionTree)(p)
	case ParseTreeType_IMPORT_SPECIFIER:
		return (*ImportSpecifierTree)(p)
	case ParseTreeType_ITER_REST:
		return (*IterRestTree)(p)
	case ParseTreeType_ITER_SPREAD:
		return (*IterSpreadTree)(p)
	case ParseTreeType_LABELLED_STATEMENT:
		return (*LabelledStatementTree)(p)
	case ParseTreeType_LITERAL_EXPRESSION:
		return (*LiteralExpressionTree)(p)
	case ParseTreeType_MEMBER_EXPRESSION:
		return (*MemberExpressionTree)(p)
	case ParseTreeType_MEMBER_LOOKUP_EXPRESSION:
		return (*MemberLookupExpressionTree)(p)
	case ParseTreeType_MISSING_PRIMARY_EXPRESSION:
		return (*MissingPrimaryExpressionTree)(p)
	case ParseTreeType_NEW_EXPRESSION:
		return (*NewExpressionTree)(p)
	case ParseTreeType_NEW_TARGET_EXPRESSION:
		return (*NewTargetExpressionTree)(p)
	case ParseTreeType_NULL:
		return (*NullTree)(p)
	case ParseTreeType_OBJECT_LITERAL_EXPRESSION:
		return (*ObjectLiteralExpressionTree)(p)
	case ParseTreeType_OBJECT_PATTERN:
		return (*ObjectPatternTree)(p)
	case ParseTreeType_OBJECT_REST:
		return (*ObjectRestTree)(p)
	case ParseTreeType_OBJECT_SPREAD:
		return (*ObjectSpreadTree)(p)
	case ParseTreeType_OPT_CHAIN_CALL_EXPRESSION:
		return (*OptChainCallExpressionTree)(p)
	case ParseTreeType_OPT_CHAIN_MEMBER_EXPRESSION:
		return (*OptionalMemberExpressionTree)(p)
	case ParseTreeType_OPT_CHAIN_MEMBER_LOOKUP_EXPRESSION:
		return (*OptionalMemberLookupExpressionTree)(p)
	case ParseTreeType_PAREN_EXPRESSION:
		return (*ParenExpressionTree)(p)
	case ParseTreeType_PROGRAM:
		return (*ProgramTree)(p)
	case ParseTreeType_PROPERTY_NAME_ASSIGNMENT:
		return (*PropertyNameAssignmentTree)(p)
	case ParseTreeType_RETURN_STATEMENT:
		return (*ReturnStatementTree)(p)
	case ParseTreeType_SET_ACCESSOR:
		return (*SetAccessorTree)(p)
	case ParseTreeType_SUPER_EXPRESSION:
		return (*SuperExpressionTree)(p)
	case ParseTreeType_SWITCH_STATEMENT:
		return (*SwitchStatementTree)(p)
	case ParseTreeType_TEMPLATE_LITERAL_EXPRESSION:
		return (*TemplateLiteralExpressionTree)(p)
	case ParseTreeType_TEMPLATE_LITERAL_PORTION:
		return (*TemplateLiteralPortionTree)(p)
	case ParseTreeType_TEMPLATE_SUBSTITUTION:
		return (*TemplateSubstitutionTree)(p)
	case ParseTreeType_THIS_EXPRESSION:
		return (*ThisExpressionTree)(p)
	case ParseTreeType_THROW_STATEMENT:
		return (*ThrowStatementTree)(p)
	case ParseTreeType_TRY_STATEMENT:
		return (*TryStatementTree)(p)
	case ParseTreeType_UNARY_EXPRESSION:
		return (*UnaryExpressionTree)(p)
	case ParseTreeType_UPDATE_EXPRESSION:
		return (*UpdateExpressionTree)(p)
	case ParseTreeType_VARIABLE_DECLARATION:
		return (*VariableDeclarationTree)(p)
	case ParseTreeType_VARIABLE_DECLARATION_LIST:
		return (*VariableDeclarationListTree)(p)
	case ParseTreeType_VARIABLE_STATEMENT:
		return (*VariableStatementTree)(p)
	case ParseTreeType_WHILE_STATEMENT:
		return (*WhileStatementTree)(p)
	case ParseTreeType_WITH_STATEMENT:
		return (*WithStatementTree)(p)
	case ParseTreeType_YIELD_EXPRESSION:
		return (*YieldExpressionTree)(p)
	}
	panic(new_IllegalStateException_String("no class of parse trees has type " + this.type__.toString()))
}

// The classes of tokens (post-flip): Token_parser.class_ holds one of them instead of a reference of the
// object to itself. The Token_parser is the first field of each.
const (
	tokenPlain_ uint8 = iota
	tokenIdentifier_
	tokenLiteral_
	tokenString_
	tokenTemplate_
)

func tokenSelf_(this *Token_parser) any {
	p := unsafe.Pointer(this)
	switch this.class_ {
	case tokenIdentifier_:
		return (*IdentifierToken)(p)
	case tokenLiteral_:
		return (*LiteralToken)(p)
	case tokenString_:
		return (*StringLiteralToken)(p)
	case tokenTemplate_:
		return (*TemplateLiteralToken)(p)
	}
	return this
}

// plainToken_ is new_Token_parser, in a token that the parser is done with if there is one.
func (this *Scanner_parser) plainToken_(type_ TokenType, location SourceRange) *Token_parser {
	if n := len(this.spare_); n > 0 {
		t := this.spare_[n-1]
		this.spare_ = this.spare_[:n-1]
		t.init_Token_parser(type_, location)
		return t
	}
	return new_Token_parser(type_, location)
}

// skip_ is eat for a caller that does not use the token.
func (this *Parser) skip_(expectedTokenType TokenType) {
	token := this.nextToken()
	if token.type__ != expectedTokenType {
		this.reportExpectedError(token, obj_(expectedTokenType))
		return
	}
	if token.class_ == tokenPlain_ {
		this.scanner.spare_ = append(this.scanner.spare_, token)
	}
}
