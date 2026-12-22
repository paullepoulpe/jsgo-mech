package closure

import (
	"fmt"
	"math/rand"
	"testing"
)

// TestTreeSelf makes a tree of each class and compares its class with the one its type stands for.
func TestTreeSelf(t *testing.T) {
	for _, tree := range []any{
		func() any { x := &ArgumentListTree{}; x.type__ = ParseTreeType_ARGUMENT_LIST; return x }(),
		func() any {
			x := &ArrayLiteralExpressionTree{}
			x.type__ = ParseTreeType_ARRAY_LITERAL_EXPRESSION
			return x
		}(),
		func() any { x := &ArrayPatternTree{}; x.type__ = ParseTreeType_ARRAY_PATTERN; return x }(),
		func() any { x := &AwaitExpressionTree{}; x.type__ = ParseTreeType_AWAIT_EXPRESSION; return x }(),
		func() any { x := &BinaryOperatorTree{}; x.type__ = ParseTreeType_BINARY_OPERATOR; return x }(),
		func() any { x := &BlockTree{}; x.type__ = ParseTreeType_BLOCK; return x }(),
		func() any { x := &BreakStatementTree{}; x.type__ = ParseTreeType_BREAK_STATEMENT; return x }(),
		func() any { x := &CallExpressionTree{}; x.type__ = ParseTreeType_CALL_EXPRESSION; return x }(),
		func() any { x := &CaseClauseTree{}; x.type__ = ParseTreeType_CASE_CLAUSE; return x }(),
		func() any { x := &CatchTree{}; x.type__ = ParseTreeType_CATCH; return x }(),
		func() any { x := &ClassDeclarationTree{}; x.type__ = ParseTreeType_CLASS_DECLARATION; return x }(),
		func() any { x := &CommaExpressionTree{}; x.type__ = ParseTreeType_COMMA_EXPRESSION; return x }(),
		func() any {
			x := &ComputedPropertyDefinitionTree{}
			x.type__ = ParseTreeType_COMPUTED_PROPERTY_DEFINITION
			return x
		}(),
		func() any {
			x := &ComputedPropertyFieldTree{}
			x.type__ = ParseTreeType_COMPUTED_PROPERTY_FIELD
			return x
		}(),
		func() any {
			x := &ComputedPropertyGetterTree{}
			x.type__ = ParseTreeType_COMPUTED_PROPERTY_GETTER
			return x
		}(),
		func() any {
			x := &ComputedPropertyMethodTree{}
			x.type__ = ParseTreeType_COMPUTED_PROPERTY_METHOD
			return x
		}(),
		func() any {
			x := &ComputedPropertySetterTree{}
			x.type__ = ParseTreeType_COMPUTED_PROPERTY_SETTER
			return x
		}(),
		func() any {
			x := &ConditionalExpressionTree{}
			x.type__ = ParseTreeType_CONDITIONAL_EXPRESSION
			return x
		}(),
		func() any { x := &ContinueStatementTree{}; x.type__ = ParseTreeType_CONTINUE_STATEMENT; return x }(),
		func() any { x := &DebuggerStatementTree{}; x.type__ = ParseTreeType_DEBUGGER_STATEMENT; return x }(),
		func() any { x := &DefaultClauseTree{}; x.type__ = ParseTreeType_DEFAULT_CLAUSE; return x }(),
		func() any { x := &DefaultParameterTree{}; x.type__ = ParseTreeType_DEFAULT_PARAMETER; return x }(),
		func() any { x := &DoWhileStatementTree{}; x.type__ = ParseTreeType_DO_WHILE_STATEMENT; return x }(),
		func() any { x := &DynamicImportTree{}; x.type__ = ParseTreeType_DYNAMIC_IMPORT_EXPRESSION; return x }(),
		func() any { x := &EmptyStatementTree{}; x.type__ = ParseTreeType_EMPTY_STATEMENT; return x }(),
		func() any { x := &ExportDeclarationTree{}; x.type__ = ParseTreeType_EXPORT_DECLARATION; return x }(),
		func() any { x := &ExportSpecifierTree{}; x.type__ = ParseTreeType_EXPORT_SPECIFIER; return x }(),
		func() any { x := &ExpressionStatementTree{}; x.type__ = ParseTreeType_EXPRESSION_STATEMENT; return x }(),
		func() any { x := &FieldDeclarationTree{}; x.type__ = ParseTreeType_FIELD_DECLARATION; return x }(),
		func() any { x := &FinallyTree{}; x.type__ = ParseTreeType_FINALLY; return x }(),
		func() any { x := &FormalParameterListTree{}; x.type__ = ParseTreeType_FORMAL_PARAMETER_LIST; return x }(),
		func() any { x := &ForAwaitOfStatementTree{}; x.type__ = ParseTreeType_FOR_AWAIT_OF_STATEMENT; return x }(),
		func() any { x := &ForInStatementTree{}; x.type__ = ParseTreeType_FOR_IN_STATEMENT; return x }(),
		func() any { x := &ForOfStatementTree{}; x.type__ = ParseTreeType_FOR_OF_STATEMENT; return x }(),
		func() any { x := &ForStatementTree{}; x.type__ = ParseTreeType_FOR_STATEMENT; return x }(),
		func() any { x := &FunctionDeclarationTree{}; x.type__ = ParseTreeType_FUNCTION_DECLARATION; return x }(),
		func() any { x := &GetAccessorTree{}; x.type__ = ParseTreeType_GET_ACCESSOR; return x }(),
		func() any { x := &IdentifierExpressionTree{}; x.type__ = ParseTreeType_IDENTIFIER_EXPRESSION; return x }(),
		func() any { x := &IfStatementTree{}; x.type__ = ParseTreeType_IF_STATEMENT; return x }(),
		func() any { x := &ImportDeclarationTree{}; x.type__ = ParseTreeType_IMPORT_DECLARATION; return x }(),
		func() any {
			x := &ImportMetaExpressionTree{}
			x.type__ = ParseTreeType_IMPORT_META_EXPRESSION
			return x
		}(),
		func() any { x := &ImportSpecifierTree{}; x.type__ = ParseTreeType_IMPORT_SPECIFIER; return x }(),
		func() any { x := &IterRestTree{}; x.type__ = ParseTreeType_ITER_REST; return x }(),
		func() any { x := &IterSpreadTree{}; x.type__ = ParseTreeType_ITER_SPREAD; return x }(),
		func() any { x := &LabelledStatementTree{}; x.type__ = ParseTreeType_LABELLED_STATEMENT; return x }(),
		func() any { x := &LiteralExpressionTree{}; x.type__ = ParseTreeType_LITERAL_EXPRESSION; return x }(),
		func() any { x := &MemberExpressionTree{}; x.type__ = ParseTreeType_MEMBER_EXPRESSION; return x }(),
		func() any {
			x := &MemberLookupExpressionTree{}
			x.type__ = ParseTreeType_MEMBER_LOOKUP_EXPRESSION
			return x
		}(),
		func() any {
			x := &MissingPrimaryExpressionTree{}
			x.type__ = ParseTreeType_MISSING_PRIMARY_EXPRESSION
			return x
		}(),
		func() any { x := &NewExpressionTree{}; x.type__ = ParseTreeType_NEW_EXPRESSION; return x }(),
		func() any { x := &NewTargetExpressionTree{}; x.type__ = ParseTreeType_NEW_TARGET_EXPRESSION; return x }(),
		func() any { x := &NullTree{}; x.type__ = ParseTreeType_NULL; return x }(),
		func() any {
			x := &ObjectLiteralExpressionTree{}
			x.type__ = ParseTreeType_OBJECT_LITERAL_EXPRESSION
			return x
		}(),
		func() any { x := &ObjectPatternTree{}; x.type__ = ParseTreeType_OBJECT_PATTERN; return x }(),
		func() any { x := &ObjectRestTree{}; x.type__ = ParseTreeType_OBJECT_REST; return x }(),
		func() any { x := &ObjectSpreadTree{}; x.type__ = ParseTreeType_OBJECT_SPREAD; return x }(),
		func() any {
			x := &OptChainCallExpressionTree{}
			x.type__ = ParseTreeType_OPT_CHAIN_CALL_EXPRESSION
			return x
		}(),
		func() any {
			x := &OptionalMemberExpressionTree{}
			x.type__ = ParseTreeType_OPT_CHAIN_MEMBER_EXPRESSION
			return x
		}(),
		func() any {
			x := &OptionalMemberLookupExpressionTree{}
			x.type__ = ParseTreeType_OPT_CHAIN_MEMBER_LOOKUP_EXPRESSION
			return x
		}(),
		func() any { x := &ParenExpressionTree{}; x.type__ = ParseTreeType_PAREN_EXPRESSION; return x }(),
		func() any { x := &ProgramTree{}; x.type__ = ParseTreeType_PROGRAM; return x }(),
		func() any {
			x := &PropertyNameAssignmentTree{}
			x.type__ = ParseTreeType_PROPERTY_NAME_ASSIGNMENT
			return x
		}(),
		func() any { x := &ReturnStatementTree{}; x.type__ = ParseTreeType_RETURN_STATEMENT; return x }(),
		func() any { x := &SetAccessorTree{}; x.type__ = ParseTreeType_SET_ACCESSOR; return x }(),
		func() any { x := &SuperExpressionTree{}; x.type__ = ParseTreeType_SUPER_EXPRESSION; return x }(),
		func() any { x := &SwitchStatementTree{}; x.type__ = ParseTreeType_SWITCH_STATEMENT; return x }(),
		func() any {
			x := &TemplateLiteralExpressionTree{}
			x.type__ = ParseTreeType_TEMPLATE_LITERAL_EXPRESSION
			return x
		}(),
		func() any {
			x := &TemplateLiteralPortionTree{}
			x.type__ = ParseTreeType_TEMPLATE_LITERAL_PORTION
			return x
		}(),
		func() any { x := &TemplateSubstitutionTree{}; x.type__ = ParseTreeType_TEMPLATE_SUBSTITUTION; return x }(),
		func() any { x := &ThisExpressionTree{}; x.type__ = ParseTreeType_THIS_EXPRESSION; return x }(),
		func() any { x := &ThrowStatementTree{}; x.type__ = ParseTreeType_THROW_STATEMENT; return x }(),
		func() any { x := &TryStatementTree{}; x.type__ = ParseTreeType_TRY_STATEMENT; return x }(),
		func() any { x := &UnaryExpressionTree{}; x.type__ = ParseTreeType_UNARY_EXPRESSION; return x }(),
		func() any { x := &UpdateExpressionTree{}; x.type__ = ParseTreeType_UPDATE_EXPRESSION; return x }(),
		func() any { x := &VariableDeclarationTree{}; x.type__ = ParseTreeType_VARIABLE_DECLARATION; return x }(),
		func() any {
			x := &VariableDeclarationListTree{}
			x.type__ = ParseTreeType_VARIABLE_DECLARATION_LIST
			return x
		}(),
		func() any { x := &VariableStatementTree{}; x.type__ = ParseTreeType_VARIABLE_STATEMENT; return x }(),
		func() any { x := &WhileStatementTree{}; x.type__ = ParseTreeType_WHILE_STATEMENT; return x }(),
		func() any { x := &WithStatementTree{}; x.type__ = ParseTreeType_WITH_STATEMENT; return x }(),
		func() any { x := &YieldExpressionTree{}; x.type__ = ParseTreeType_YIELD_EXPRESSION; return x }(),
	} {
		self := tree.(ParseTree_as).as_ParseTree().self()
		if self != tree {
			t.Errorf("self of a %T is a %T", tree, self)
		}
	}
	if (*ParseTree)(nil).self() != nil || (*Token_parser)(nil).self() != nil {
		t.Error("self of null is not null")
	}
	for i, token := range []any{new_Token_parser(TokenType_ARROW, SourceRange{}), new_IdentifierToken(SourceRange{}, "a"), new_LiteralToken(TokenType_NUMBER, "1", SourceRange{}), new_StringLiteralToken("b", SourceRange{}, false), new_TemplateLiteralToken(TokenType_TEMPLATE_HEAD, "c", "", 0, SourcePosition_util{}, SourceRange{})} {
		p := token.(Token_parser_as).as_Token_parser()
		if p.self() != token || p.toString() != []string{"=>", "a", "1", "b", "c"}[i] {
			t.Errorf("self of a %T is a %T: %s", token, p.self(), p.toString())
		}
	}
}

func TestReservedNames(t *testing.T) {
	random := rand.New(rand.NewSource(1))
	for i := 0; i < 500; i++ {
		want := newTSet_(tc_string)
		for k := random.Intn(24); k > 0; k-- {
			want.Add(istr_(int64(random.Intn(30))))
		}
		var r, other reservedNames_
		r.copyOf_(want)
		other.copyOf_(want)
		n := want.Len()
		for k := 0; k < 40; k++ {
			name := istr_(int64(random.Intn(30)))
			if r.Has(name) != want.Has(name) || r.IsEmpty() != want.IsEmpty() {
				t.Fatal(name)
			}
			r.Delete(name)
			want.Delete(name)
		}
		if r.asSetT_().size() != want.Len() || other.asSetT_().size() != n {
			t.Fatal("the sizes differ")
		}
	}
}

func TestStrIdJoin(t *testing.T) {
	for i := 0; i < 3000; i++ {
		left, prop := fmt.Sprint("left", i%700), fmt.Sprint("prop", i%11)
		id := strIdJoin_(left, prop)
		if id != strid_(left+"."+prop) || strid_str_(id) != left+"."+prop {
			t.Fatal(left, prop)
		}
	}
	for i := 0; i < 700; i++ {
		if s := fmt.Sprint("left", i, ".prop", i%11); strid_str_(strid_(s)) != s {
			t.Fatal(s)
		}
	}
}
