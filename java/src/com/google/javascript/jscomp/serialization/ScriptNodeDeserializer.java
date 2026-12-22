/*
 * Copyright 2021 The Closure Compiler Authors.
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.google.javascript.jscomp.serialization;

import static java.util.Collections.unmodifiableList;

import com.google.common.base.Optional;
import com.google.common.collect.ImmutableList;
import com.google.javascript.jscomp.SourceFile;
import com.google.javascript.jscomp.parsing.FeatureCollector;
import com.google.javascript.jscomp.parsing.FeatureCollector.FeatureContext;
import com.google.javascript.rhino.IR;
import com.google.javascript.rhino.Node;
import com.google.javascript.rhino.Token;
import com.google.protobuf.ByteString;
import com.google.protobuf.CodedInputStream;
import com.google.protobuf.ExtensionRegistry;
import com.google.protobuf.WireFormat;
import java.io.IOException;
import java.math.BigInteger;
import java.util.ArrayList;
import java.util.List;
import org.jspecify.annotations.Nullable;

/**
 * Class that deserializes an AstNode-tree representing a SCRIPT into a Node-tree.
 *
 * <p>This process depends on other information from the TypedAST format, but the output it limited
 * to only a single SCRIPT. The other deserialized content must be provided beforehand.
 */
final class ScriptNodeDeserializer {

  private final SourceFile sourceFile;
  private final ByteString scriptBytes;
  private final java.util.Optional<String> sourceMappingURL;
  private final Optional<ColorPool.ShardView> colorPoolShard;
  private final StringPool stringPool;
  private final ImmutableList<SourceFile> filePool;

  ScriptNodeDeserializer(
      LazyAst ast,
      StringPool stringPool,
      Optional<ColorPool.ShardView> colorPoolShard,
      ImmutableList<SourceFile> filePool) {
    this.scriptBytes = ast.getScript();
    this.sourceFile = filePool.get(ast.getSourceFile() - 1);
    this.sourceMappingURL = java.util.Optional.ofNullable(ast.getSourceMappingUrl());
    this.colorPoolShard = colorPoolShard;
    this.stringPool = stringPool;
    this.filePool = filePool;
  }

  public Node deserializeNew() {
    return new Runner().run();
  }

  private final class Runner {
    private final FeatureCollector featureCollector = new FeatureCollector();
    private int previousLine = 0;
    private int previousColumn = 0;
    // What visit() read of the node it is at. One object serves all nodes, since visit() is done
    // with it before it visits the first child.
    private final AstNodeFields astNode = new AstNodeFields();

    Node run() {
      try {
        byte[] bytes = this.owner().scriptBytes.toByteArray();

        ArrayList<FeatureContext> contextStack = new ArrayList<>();
        contextStack.addLast(FeatureContext.NONE);

        Node scriptNode =
            this.visit(
                bytes,
                0,
                bytes.length,
                contextStack,
                this.owner().createSourceInfoTemplate(this.owner().sourceFile));
        scriptNode.setFeatureSet(featureCollector.allFeatures());
        return scriptNode;
      } catch (IOException ex) {
        throw new MalformedTypedAstException(this.owner().sourceFile, ex);
      }
    }

    private ScriptNodeDeserializer owner() {
      return ScriptNodeDeserializer.this;
    }

    /**
     * Visits a single AST node and returns the corresponding Node.
     *
     * <p>The node is read from its bytes. No AstNode message is made for it.
     *
     * @param bytes The serialized script.
     * @param start Where the serialized AstNode starts in {@code bytes}.
     * @param end Where it ends.
     * @param contextStack The context stack to use for the node.
     * @param sourceFileTemplate A template node to use for the node.
     */
    private Node visit(
        byte[] bytes,
        int start,
        int end,
        List<FeatureContext> contextStack,
        @Nullable Node sourceFileTemplate)
        throws IOException {
      astNode.readFrom(CodedInputStream.newInstance(bytes, start, end - start));
      if (sourceFileTemplate == null || astNode.getSourceFile() != 0) {
        // 0 == 'not set'
        sourceFileTemplate =
            this.owner()
                .createSourceInfoTemplate(this.owner().filePool.get(astNode.getSourceFile() - 1));
      }

      int currentLine = this.previousLine + astNode.getRelativeLine();
      int currentColumn = this.previousColumn + astNode.getRelativeColumn();

      Node n = this.owner().deserializeSingleNode(astNode, sourceFileTemplate);
      if (astNode.hasType() && this.owner().colorPoolShard.isPresent()) {
        n.setColor(this.owner().colorPoolShard.get().getColor(astNode.getType()));
      }
      int originalNamePointer = astNode.getOriginalNamePointer();
      int children = astNode.getChildCount();
      int childrenStart = start + astNode.getChildrenOffset();
      long properties = astNode.getBooleanProperties();
      if (properties > 0) {
        n.deserializeProperties(
            filterOutCastProp(properties), sourceFileTemplate.getIsInClosureUnawareSubtree());
      }
      n.setJSDocInfo(JSDocSerializer.deserializeJsdoc(astNode.getJsdoc(), stringPool));
      n.setLinenoCharno(currentLine, currentColumn);
      this.previousLine = currentLine;
      this.previousColumn = currentColumn;
      if (contextStack != null) {
        // Note: We use unmodifiableList() instead of ImmutableList for performance reasons.
        contextStack.addLast(
            this.featureCollector.visitSingleNode(unmodifiableList(contextStack), n));
      }

      if (Node.hasBitSet(properties, NodeProperty.CLOSURE_UNAWARE_SHADOW.getNumber())) {
        CodedInputStream shadowStream =
            CodedInputStream.newInstance(bytes, childrenStart, end - childrenStart);
        int shadowLength = skipToNextChild(shadowStream);
        int shadowStart = childrenStart + shadowStream.getTotalBytesRead();
        Node closureUnawareSubtreeTemplateNode = sourceFileTemplate.cloneTree();
        closureUnawareSubtreeTemplateNode.setIsInClosureUnawareSubtree(true);
        // Note: we intentionally pass `contextStack` to visit() in order to capture any
        // language features present in the shadow AST, like const syntax, into the main AST
        // featureset. We are doing this to align ScriptNodeDeserializer with the existing behavior
        // in IRFactory. (In the future we could consider instead giving each shadow AST script
        // its own separate featureset, but that would be a larger change.)
        Node shadowedCode =
            this.visit(
                bytes,
                shadowStart,
                shadowStart + shadowLength,
                contextStack,
                closureUnawareSubtreeTemplateNode);
        // The shadowed code is only the "source" parts of the shadow structure, and does not
        // include the synthetic code that is needed for the compiler to consider it a valid
        // standalone AST. We recreate that here.
        // This must be kept in sync with the shadow structure created by TypedAstSerializer.
        Node shadowRoot = IR.root(IR.script(IR.exprResult(shadowedCode)));
        shadowRoot.clonePropsFrom(closureUnawareSubtreeTemplateNode);
        shadowRoot.getFirstChild().clonePropsFrom(closureUnawareSubtreeTemplateNode);
        shadowRoot.getFirstFirstChild().clonePropsFrom(closureUnawareSubtreeTemplateNode);

        n.setClosureUnawareShadow(shadowRoot);
        this.owner().setOriginalNameIfPresent(originalNamePointer, n);
        return n;
      }

      if (children > 0) {
        CodedInputStream childStream =
            CodedInputStream.newInstance(bytes, childrenStart, end - childrenStart);
        for (int i = 0; i < children; i++) {
          int childLength = skipToNextChild(childStream);
          int childStart = childrenStart + childStream.getTotalBytesRead();
          childStream.skipRawBytes(childLength);
          n.addChildToBack(
              this.visit(
                  bytes, childStart, childStart + childLength, contextStack, sourceFileTemplate));
        }
      }

      contextStack.removeLast();

      this.owner().setOriginalNameIfPresent(originalNamePointer, n);
      return n;
    }

    /** Reads up to the bytes of the next child of an AstNode, and returns their number. */
    private static int skipToNextChild(CodedInputStream in) throws IOException {
      int tag = in.readTag();
      while (tag != AstNodeFields.CHILD_TAG) {
        in.skipField(tag);
        tag = in.readTag();
      }
      return in.readRawVarint32();
    }
  }

  /** The fields of a serialized AstNode, except for its children. */
  private static final class AstNodeFields {
    static final int CHILD_TAG =
        tag(AstNode.CHILD_FIELD_NUMBER, WireFormat.WIRETYPE_LENGTH_DELIMITED);

    private static final int KIND_TAG = tag(AstNode.KIND_FIELD_NUMBER, WireFormat.WIRETYPE_VARINT);
    private static final int STRING_VALUE_POINTER_TAG =
        tag(AstNode.STRING_VALUE_POINTER_FIELD_NUMBER, WireFormat.WIRETYPE_VARINT);
    private static final int DOUBLE_VALUE_TAG =
        tag(AstNode.DOUBLE_VALUE_FIELD_NUMBER, WireFormat.WIRETYPE_FIXED64);
    private static final int TEMPLATE_STRING_VALUE_TAG =
        tag(AstNode.TEMPLATE_STRING_VALUE_FIELD_NUMBER, WireFormat.WIRETYPE_LENGTH_DELIMITED);
    private static final int RELATIVE_LINE_TAG =
        tag(AstNode.RELATIVE_LINE_FIELD_NUMBER, WireFormat.WIRETYPE_VARINT);
    private static final int RELATIVE_COLUMN_TAG =
        tag(AstNode.RELATIVE_COLUMN_FIELD_NUMBER, WireFormat.WIRETYPE_VARINT);
    private static final int JSDOC_TAG =
        tag(AstNode.JSDOC_FIELD_NUMBER, WireFormat.WIRETYPE_LENGTH_DELIMITED);
    private static final int ORIGINAL_NAME_POINTER_TAG =
        tag(AstNode.ORIGINAL_NAME_POINTER_FIELD_NUMBER, WireFormat.WIRETYPE_VARINT);
    private static final int BOOLEAN_PROPERTIES_TAG =
        tag(AstNode.BOOLEAN_PROPERTIES_FIELD_NUMBER, WireFormat.WIRETYPE_VARINT);
    private static final int TYPE_TAG = tag(AstNode.TYPE_FIELD_NUMBER, WireFormat.WIRETYPE_VARINT);
    private static final int SOURCE_FILE_TAG =
        tag(AstNode.SOURCE_FILE_FIELD_NUMBER, WireFormat.WIRETYPE_VARINT);

    private NodeKind kind;
    private int childCount;
    private int childrenOffset;
    private int stringValuePointer;
    private double doubleValue;
    private TemplateStringValue templateStringValue;
    private int relativeLine;
    private int relativeColumn;
    private OptimizationJsdoc jsdoc;
    private int originalNamePointer;
    private long booleanProperties;
    private boolean hasType;
    private int type;
    private int sourceFile;

    private static int tag(int fieldNumber, int wireType) {
      return (fieldNumber << 3) | wireType;
    }

    /** Reads an AstNode that takes up all of the stream. */
    void readFrom(CodedInputStream in) throws IOException {
      this.kind = NodeKind.NODE_KIND_UNSPECIFIED;
      this.childCount = 0;
      this.childrenOffset = 0;
      this.stringValuePointer = 0;
      this.doubleValue = 0;
      this.templateStringValue = TemplateStringValue.getDefaultInstance();
      this.relativeLine = 0;
      this.relativeColumn = 0;
      this.jsdoc = OptimizationJsdoc.getDefaultInstance();
      this.originalNamePointer = 0;
      this.booleanProperties = 0;
      this.hasType = false;
      this.type = 0;
      this.sourceFile = 0;

      while (true) {
        int offset = in.getTotalBytesRead();
        int tag = in.readTag();
        if (tag == 0) {
          return;
        } else if (tag == KIND_TAG) {
          this.kind = NodeKind.forNumber(in.readEnum());
          if (this.kind == null) {
            this.kind = NodeKind.UNRECOGNIZED;
          }
        } else if (tag == CHILD_TAG) {
          if (this.childCount == 0) {
            this.childrenOffset = offset;
          }
          this.childCount++;
          in.skipRawBytes(in.readRawVarint32());
        } else if (tag == STRING_VALUE_POINTER_TAG) {
          this.stringValuePointer = in.readUInt32();
        } else if (tag == DOUBLE_VALUE_TAG) {
          this.doubleValue = in.readDouble();
        } else if (tag == RELATIVE_LINE_TAG) {
          this.relativeLine = in.readSInt32();
        } else if (tag == RELATIVE_COLUMN_TAG) {
          this.relativeColumn = in.readSInt32();
        } else if (tag == JSDOC_TAG) {
          this.jsdoc =
              in.readMessage(OptimizationJsdoc.parser(), ExtensionRegistry.getEmptyRegistry());
        } else if (tag == TEMPLATE_STRING_VALUE_TAG) {
          this.templateStringValue =
              in.readMessage(TemplateStringValue.parser(), ExtensionRegistry.getEmptyRegistry());
        } else if (tag == ORIGINAL_NAME_POINTER_TAG) {
          this.originalNamePointer = in.readUInt32();
        } else if (tag == BOOLEAN_PROPERTIES_TAG) {
          this.booleanProperties = in.readInt64();
        } else if (tag == TYPE_TAG) {
          this.hasType = true;
          this.type = in.readInt32();
        } else if (tag == SOURCE_FILE_TAG) {
          this.sourceFile = in.readUInt32();
        } else {
          in.skipField(tag);
        }
      }
    }

    NodeKind getKind() {
      return kind;
    }

    int getChildCount() {
      return childCount;
    }

    /** Where the first child's tag is, counted from the start of the node. */
    int getChildrenOffset() {
      return childrenOffset;
    }

    int getStringValuePointer() {
      return stringValuePointer;
    }

    double getDoubleValue() {
      return doubleValue;
    }

    TemplateStringValue getTemplateStringValue() {
      return templateStringValue;
    }

    int getRelativeLine() {
      return relativeLine;
    }

    int getRelativeColumn() {
      return relativeColumn;
    }

    OptimizationJsdoc getJsdoc() {
      return jsdoc;
    }

    int getOriginalNamePointer() {
      return originalNamePointer;
    }

    long getBooleanProperties() {
      return booleanProperties;
    }

    boolean hasType() {
      return hasType;
    }

    int getType() {
      return type;
    }

    int getSourceFile() {
      return sourceFile;
    }

    @Override
    public String toString() {
      return "kind: " + kind;
    }
  }

  public java.util.Optional<String> getSourceMappingURL() {
    return sourceMappingURL;
  }

  public SourceFile getSourceFile() {
    return sourceFile;
  }

  /**
   * Create a template node to use as a source of common attributes.
   *
   * <p>This allows the prop structure to be shared among all the node from this source file. This
   * reduces the cost of these properties to O(nodes) to O(files).
   */
  private Node createSourceInfoTemplate(SourceFile file) {
    // The Node type choice is arbitrary.
    Node sourceInfoTemplate = new Node(Token.SCRIPT);
    sourceInfoTemplate.setStaticSourceFile(file);
    return sourceInfoTemplate;
  }

  private void setOriginalNameIfPresent(int originalNamePointer, Node n) {
    if (originalNamePointer != 0) {
      n.setOriginalNameFromStringPool(this.stringPool.getInternedStrings(), originalNamePointer);
    }
  }

  /**
   * Creates a new string node with the given token & string value of the AstNode
   *
   * <p>Prefer calling this method over calling a regular Node.* or IR.* method when possible. This
   * method integrates with {@link RhinoStringPool} to cache String interning results.
   */
  private Node stringNode(Token token, AstNodeFields n, Node templateNode) {
    Node str =
        Node.newString(token, this.stringPool.getInternedStrings(), n.getStringValuePointer());
    str.clonePropsFrom(templateNode);
    return str;
  }

  private Node newNodeFromTemplate(Token token, Node templateNode) {
    Node n = templateNode.cloneTree();
    n.setToken(token);
    return n;
  }

  @SuppressWarnings("StatementSwitchToExpressionSwitch") // Mostly simple one-line cases
  private Node deserializeSingleNode(AstNodeFields n, Node templateNode) {
    switch (n.getKind()) {
      case SOURCE_FILE:
        return newNodeFromTemplate(Token.SCRIPT, templateNode);

      case NUMBER_LITERAL:
        Node numberNode = IR.number(n.getDoubleValue());
        numberNode.clonePropsFrom(templateNode);
        return numberNode;
      case STRING_LITERAL:
        return stringNode(Token.STRINGLIT, n, templateNode);
      case IDENTIFIER:
        return stringNode(Token.NAME, n, templateNode);
      case FALSE:
        return newNodeFromTemplate(Token.FALSE, templateNode);
      case TRUE:
        return newNodeFromTemplate(Token.TRUE, templateNode);
      case NULL:
        return newNodeFromTemplate(Token.NULL, templateNode);
      case THIS:
        return newNodeFromTemplate(Token.THIS, templateNode);
      case VOID:
        return newNodeFromTemplate(Token.VOID, templateNode);
      case BIGINT_LITERAL:
        String bigintString = this.stringPool.get(n.getStringValuePointer());
        Node bi = IR.bigint(new BigInteger(bigintString));
        bi.clonePropsFrom(templateNode);
        return bi;
      case REGEX_LITERAL:
        return newNodeFromTemplate(Token.REGEXP, templateNode);
      case ARRAY_LITERAL:
        return newNodeFromTemplate(Token.ARRAYLIT, templateNode);
      case OBJECT_LITERAL:
        return newNodeFromTemplate(Token.OBJECTLIT, templateNode);

      case ASSIGNMENT:
        return newNodeFromTemplate(Token.ASSIGN, templateNode);
      case CALL:
        return newNodeFromTemplate(Token.CALL, templateNode);
      case NEW:
        return newNodeFromTemplate(Token.NEW, templateNode);
      case PROPERTY_ACCESS:
        return stringNode(Token.GETPROP, n, templateNode);
      case ELEMENT_ACCESS:
        return newNodeFromTemplate(Token.GETELEM, templateNode);

      case COMMA:
        return newNodeFromTemplate(Token.COMMA, templateNode);
      case BOOLEAN_OR:
        return newNodeFromTemplate(Token.OR, templateNode);
      case BOOLEAN_AND:
        return newNodeFromTemplate(Token.AND, templateNode);
      case HOOK:
        return newNodeFromTemplate(Token.HOOK, templateNode);
      case EQUAL:
        return newNodeFromTemplate(Token.EQ, templateNode);
      case NOT_EQUAL:
        return newNodeFromTemplate(Token.NE, templateNode);
      case LESS_THAN:
        return newNodeFromTemplate(Token.LT, templateNode);
      case LESS_THAN_EQUAL:
        return newNodeFromTemplate(Token.LE, templateNode);
      case GREATER_THAN:
        return newNodeFromTemplate(Token.GT, templateNode);
      case GREATER_THAN_EQUAL:
        return newNodeFromTemplate(Token.GE, templateNode);
      case TRIPLE_EQUAL:
        return newNodeFromTemplate(Token.SHEQ, templateNode);
      case NOT_TRIPLE_EQUAL:
        return newNodeFromTemplate(Token.SHNE, templateNode);
      case NOT:
        return newNodeFromTemplate(Token.NOT, templateNode);
      case POSITIVE:
        return newNodeFromTemplate(Token.POS, templateNode);
      case NEGATIVE:
        return newNodeFromTemplate(Token.NEG, templateNode);
      case TYPEOF:
        return newNodeFromTemplate(Token.TYPEOF, templateNode);
      case INSTANCEOF:
        return newNodeFromTemplate(Token.INSTANCEOF, templateNode);
      case IN:
        return newNodeFromTemplate(Token.IN, templateNode);

      case ADD:
        return newNodeFromTemplate(Token.ADD, templateNode);
      case SUBTRACT:
        return newNodeFromTemplate(Token.SUB, templateNode);
      case MULTIPLY:
        return newNodeFromTemplate(Token.MUL, templateNode);
      case DIVIDE:
        return newNodeFromTemplate(Token.DIV, templateNode);
      case MODULO:
        return newNodeFromTemplate(Token.MOD, templateNode);
      case EXPONENT:
        return newNodeFromTemplate(Token.EXPONENT, templateNode);
      case BITWISE_NOT:
        return newNodeFromTemplate(Token.BITNOT, templateNode);
      case BITWISE_OR:
        return newNodeFromTemplate(Token.BITOR, templateNode);
      case BITWISE_AND:
        return newNodeFromTemplate(Token.BITAND, templateNode);
      case BITWISE_XOR:
        return newNodeFromTemplate(Token.BITXOR, templateNode);
      case LEFT_SHIFT:
        return newNodeFromTemplate(Token.LSH, templateNode);
      case RIGHT_SHIFT:
        return newNodeFromTemplate(Token.RSH, templateNode);
      case UNSIGNED_RIGHT_SHIFT:
        return newNodeFromTemplate(Token.URSH, templateNode);
      case PRE_INCREMENT:
        return newNodeFromTemplate(Token.INC, templateNode);
      case POST_INCREMENT:
        Node postInc = newNodeFromTemplate(Token.INC, templateNode);
        postInc.putBooleanProp(Node.INCRDECR_PROP, true);
        return postInc;
      case PRE_DECREMENT:
        return newNodeFromTemplate(Token.DEC, templateNode);
      case POST_DECREMENT:
        Node postDec = newNodeFromTemplate(Token.DEC, templateNode);
        postDec.putBooleanProp(Node.INCRDECR_PROP, true);
        return postDec;

      case ASSIGN_ADD:
        return newNodeFromTemplate(Token.ASSIGN_ADD, templateNode);
      case ASSIGN_SUBTRACT:
        return newNodeFromTemplate(Token.ASSIGN_SUB, templateNode);
      case ASSIGN_MULTIPLY:
        return newNodeFromTemplate(Token.ASSIGN_MUL, templateNode);
      case ASSIGN_DIVIDE:
        return newNodeFromTemplate(Token.ASSIGN_DIV, templateNode);
      case ASSIGN_MODULO:
        return newNodeFromTemplate(Token.ASSIGN_MOD, templateNode);
      case ASSIGN_EXPONENT:
        return newNodeFromTemplate(Token.ASSIGN_EXPONENT, templateNode);
      case ASSIGN_BITWISE_OR:
        return newNodeFromTemplate(Token.ASSIGN_BITOR, templateNode);
      case ASSIGN_BITWISE_AND:
        return newNodeFromTemplate(Token.ASSIGN_BITAND, templateNode);
      case ASSIGN_BITWISE_XOR:
        return newNodeFromTemplate(Token.ASSIGN_BITXOR, templateNode);
      case ASSIGN_LEFT_SHIFT:
        return newNodeFromTemplate(Token.ASSIGN_LSH, templateNode);
      case ASSIGN_RIGHT_SHIFT:
        return newNodeFromTemplate(Token.ASSIGN_RSH, templateNode);
      case ASSIGN_UNSIGNED_RIGHT_SHIFT:
        return newNodeFromTemplate(Token.ASSIGN_URSH, templateNode);

      case YIELD:
        return newNodeFromTemplate(Token.YIELD, templateNode);
      case AWAIT:
        return newNodeFromTemplate(Token.AWAIT, templateNode);
      case DELETE:
        return newNodeFromTemplate(Token.DELPROP, templateNode);
      case TAGGED_TEMPLATELIT:
        return newNodeFromTemplate(Token.TAGGED_TEMPLATELIT, templateNode);
      case TEMPLATELIT:
        return newNodeFromTemplate(Token.TEMPLATELIT, templateNode);
      case TEMPLATELIT_SUB:
        return newNodeFromTemplate(Token.TEMPLATELIT_SUB, templateNode);
      case TEMPLATELIT_STRING:
        {
          TemplateStringValue templateStringValue = n.getTemplateStringValue();
          Node templateLitString =
              Node.newTemplateLitString(
                  this.stringPool.getInternedStrings(),
                  templateStringValue.getCookedStringPointer(),
                  templateStringValue.getRawStringPointer());
          templateLitString.clonePropsFrom(templateNode);
          return templateLitString;
        }
      case NEW_TARGET:
        return newNodeFromTemplate(Token.NEW_TARGET, templateNode);
      case COMPUTED_PROP:
        return newNodeFromTemplate(Token.COMPUTED_PROP, templateNode);
      case IMPORT_META:
        return newNodeFromTemplate(Token.IMPORT_META, templateNode);
      case OPTCHAIN_PROPERTY_ACCESS:
        return stringNode(Token.OPTCHAIN_GETPROP, n, templateNode);
      case OPTCHAIN_CALL:
        return newNodeFromTemplate(Token.OPTCHAIN_CALL, templateNode);
      case OPTCHAIN_ELEMENT_ACCESS:
        return newNodeFromTemplate(Token.OPTCHAIN_GETELEM, templateNode);
      case COALESCE:
        return newNodeFromTemplate(Token.COALESCE, templateNode);
      case DYNAMIC_IMPORT:
        return newNodeFromTemplate(Token.DYNAMIC_IMPORT, templateNode);

      case ASSIGN_OR:
        return newNodeFromTemplate(Token.ASSIGN_OR, templateNode);
      case ASSIGN_AND:
        return newNodeFromTemplate(Token.ASSIGN_AND, templateNode);
      case ASSIGN_COALESCE:
        return newNodeFromTemplate(Token.ASSIGN_COALESCE, templateNode);

      case EXPRESSION_STATEMENT:
        return newNodeFromTemplate(Token.EXPR_RESULT, templateNode);
      case BREAK_STATEMENT:
        return newNodeFromTemplate(Token.BREAK, templateNode);
      case CONTINUE_STATEMENT:
        return newNodeFromTemplate(Token.CONTINUE, templateNode);
      case DEBUGGER_STATEMENT:
        return newNodeFromTemplate(Token.DEBUGGER, templateNode);
      case DO_STATEMENT:
        return newNodeFromTemplate(Token.DO, templateNode);
      case FOR_STATEMENT:
        return newNodeFromTemplate(Token.FOR, templateNode);
      case FOR_IN_STATEMENT:
        return newNodeFromTemplate(Token.FOR_IN, templateNode);
      case FOR_OF_STATEMENT:
        return newNodeFromTemplate(Token.FOR_OF, templateNode);
      case FOR_AWAIT_OF_STATEMENT:
        return newNodeFromTemplate(Token.FOR_AWAIT_OF, templateNode);
      case IF_STATEMENT:
        return newNodeFromTemplate(Token.IF, templateNode);
      case RETURN_STATEMENT:
        return newNodeFromTemplate(Token.RETURN, templateNode);
      case SWITCH_STATEMENT:
        return newNodeFromTemplate(Token.SWITCH, templateNode);
      case SWITCH_BODY:
        return newNodeFromTemplate(Token.SWITCH_BODY, templateNode);
      case THROW_STATEMENT:
        return newNodeFromTemplate(Token.THROW, templateNode);
      case TRY_STATEMENT:
        return newNodeFromTemplate(Token.TRY, templateNode);
      case WHILE_STATEMENT:
        return newNodeFromTemplate(Token.WHILE, templateNode);
      case EMPTY:
        return newNodeFromTemplate(Token.EMPTY, templateNode);
      case WITH:
        return newNodeFromTemplate(Token.WITH, templateNode);
      case IMPORT:
        return newNodeFromTemplate(Token.IMPORT, templateNode);
      case EXPORT:
        return newNodeFromTemplate(Token.EXPORT, templateNode);

      case VAR_DECLARATION:
        return newNodeFromTemplate(Token.VAR, templateNode);
      case CONST_DECLARATION:
        return newNodeFromTemplate(Token.CONST, templateNode);
      case LET_DECLARATION:
        return newNodeFromTemplate(Token.LET, templateNode);
      case FUNCTION_LITERAL:
        return newNodeFromTemplate(Token.FUNCTION, templateNode);
      case CLASS_LITERAL:
        return newNodeFromTemplate(Token.CLASS, templateNode);

      case BLOCK:
        return newNodeFromTemplate(Token.BLOCK, templateNode);
      case LABELED_STATEMENT:
        return newNodeFromTemplate(Token.LABEL, templateNode);
      case LABELED_NAME:
        return stringNode(Token.LABEL_NAME, n, templateNode);
      case CLASS_MEMBERS:
        return newNodeFromTemplate(Token.CLASS_MEMBERS, templateNode);
      case METHOD_DECLARATION:
        return stringNode(Token.MEMBER_FUNCTION_DEF, n, templateNode);
      case FIELD_DECLARATION:
        return stringNode(Token.MEMBER_FIELD_DEF, n, templateNode);
      case COMPUTED_PROP_FIELD:
        return newNodeFromTemplate(Token.COMPUTED_FIELD_DEF, templateNode);
      case PARAMETER_LIST:
        return newNodeFromTemplate(Token.PARAM_LIST, templateNode);
      case RENAMABLE_STRING_KEY:
        return stringNode(Token.STRING_KEY, n, templateNode);
      case QUOTED_STRING_KEY:
        Node quotedStringKey = stringNode(Token.STRING_KEY, n, templateNode);
        quotedStringKey.setQuotedStringKey();
        return quotedStringKey;
      case CASE:
        return newNodeFromTemplate(Token.CASE, templateNode);
      case DEFAULT_CASE:
        return newNodeFromTemplate(Token.DEFAULT_CASE, templateNode);
      case CATCH:
        return newNodeFromTemplate(Token.CATCH, templateNode);
      case SUPER:
        return newNodeFromTemplate(Token.SUPER, templateNode);
      case ARRAY_PATTERN:
        return newNodeFromTemplate(Token.ARRAY_PATTERN, templateNode);
      case OBJECT_PATTERN:
        return newNodeFromTemplate(Token.OBJECT_PATTERN, templateNode);
      case DESTRUCTURING_LHS:
        return newNodeFromTemplate(Token.DESTRUCTURING_LHS, templateNode);
      case DEFAULT_VALUE:
        return newNodeFromTemplate(Token.DEFAULT_VALUE, templateNode);

      case RENAMABLE_GETTER_DEF:
      case QUOTED_GETTER_DEF:
        Node getterDef = stringNode(Token.GETTER_DEF, n, templateNode);
        if (n.getKind().equals(NodeKind.QUOTED_GETTER_DEF)) {
          getterDef.setQuotedStringKey();
        }
        return getterDef;
      case RENAMABLE_SETTER_DEF:
      case QUOTED_SETTER_DEF:
        Node setterDef = stringNode(Token.SETTER_DEF, n, templateNode);
        if (n.getKind().equals(NodeKind.QUOTED_SETTER_DEF)) {
          setterDef.setQuotedStringKey();
        }
        return setterDef;

      case IMPORT_SPECS:
        return newNodeFromTemplate(Token.IMPORT_SPECS, templateNode);
      case IMPORT_SPEC:
        return newNodeFromTemplate(Token.IMPORT_SPEC, templateNode);
      case IMPORT_STAR:
        return stringNode(Token.IMPORT_STAR, n, templateNode);
      case EXPORT_SPECS:
        return newNodeFromTemplate(Token.EXPORT_SPECS, templateNode);
      case EXPORT_SPEC:
        return newNodeFromTemplate(Token.EXPORT_SPEC, templateNode);
      case MODULE_BODY:
        return newNodeFromTemplate(Token.MODULE_BODY, templateNode);
      case ITER_REST:
        return newNodeFromTemplate(Token.ITER_REST, templateNode);
      case ITER_SPREAD:
        return newNodeFromTemplate(Token.ITER_SPREAD, templateNode);
      case OBJECT_REST:
        return newNodeFromTemplate(Token.OBJECT_REST, templateNode);
      case OBJECT_SPREAD:
        return newNodeFromTemplate(Token.OBJECT_SPREAD, templateNode);

      case NODE_KIND_UNSPECIFIED:
      case UNRECOGNIZED:
        break;
    }
    throw new IllegalStateException("Unexpected serialized kind for AstNode: " + n);
  }

  /**
   * If no colors are being deserialized, filters out any NodeProperty.COLOR_BEFORE_CASTs
   *
   * <p>This is because it doesn't make sense to have that property present on nodes that don't have
   * colors.
   */
  private long filterOutCastProp(long nodeProperties) {
    if (colorPoolShard.isPresent()) {
      return nodeProperties; // we are deserializing colors, so this is fine.
    }
    return nodeProperties & ~(1L << NodeProperty.COLOR_FROM_CAST.getNumber());
  }
}
