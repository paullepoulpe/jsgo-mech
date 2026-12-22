/*
 * Copyright 2016 The Closure Compiler Authors.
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
package com.google.javascript.jscomp;

import com.google.common.collect.ImmutableMap;
import com.google.javascript.jscomp.NodeTraversal.AbstractPostOrderCallback;
import com.google.javascript.rhino.Node;
import com.google.javascript.rhino.jstype.FunctionType;
import com.google.javascript.rhino.jstype.JSType;
import com.google.javascript.rhino.jstype.ObjectType;
import java.util.Map;

/**
 * Performs correctness checks which are specific to J2CL-generated patterns.
 */
public class J2clChecksPass extends AbstractPostOrderCallback implements CompilerPass {

  static final DiagnosticType J2CL_REFERENCE_EQUALITY =
      DiagnosticType.warning(
          "JSC_J2CL_REFERENCE_EQUALITY",
          "Reference equality may not be used with the specified type: {0}");

  /** Types for which using reference equality is an error. Mapped from name to filename. */
  static final ImmutableMap<String, String> REFERENCE_EQUALITY_TYPE_PATTERNS =
      ImmutableMap.of(
          "java.lang.Integer", "java/lang/Integer.impl.java.js",
          "java.lang.Float", "java/lang/Float.impl.java.js",
          "goog.math.Long", "javascript/closure/math/long.js");

  private final AbstractCompiler compiler;

  J2clChecksPass(AbstractCompiler compiler) {
    this.compiler = compiler;
  }

  @Override
  public void visit(NodeTraversal unused, Node n, Node parent) {
    if (n.isSHEQ() || n.isEQ() || n.isSHNE() || n.isNE()) {
      checkReferenceEquality(n);
    }
  }

  /** Reports an error if the node is a reference equality check of a type that forbids it. */
  private void checkReferenceEquality(Node n) {
    JSType firstJsType = n.getFirstChild().getJSType();
    JSType lastJsType = n.getLastChild().getJSType();
    if (isNullType(firstJsType) || isNullType(lastJsType)) {
      return;
    }
    // The file of a type does not depend on the pattern: find it once.
    String firstSourceName = getTypeSourceName(firstJsType);
    String lastSourceName = getTypeSourceName(lastJsType);
    if (firstSourceName.isEmpty() && lastSourceName.isEmpty()) {
      return;
    }
    for (Map.Entry<String, String> pattern : REFERENCE_EQUALITY_TYPE_PATTERNS.entrySet()) {
      String fileName = pattern.getValue();
      if (firstSourceName.endsWith(fileName) || lastSourceName.endsWith(fileName)) {
        compiler.report(JSError.make(n, J2CL_REFERENCE_EQUALITY, pattern.getKey()));
      }
    }
  }

  private boolean isNullType(JSType jsType) {
    if (jsType == null) {
      return false;
    }
    return jsType.isNullType() || jsType.isVoidType();
  }

  /** The file that declares the constructor of the type, or "" if there is none. */
  private static String getTypeSourceName(JSType jsType) {
    if (jsType == null) {
      return "";
    }
    ObjectType objectType = jsType.restrictByNotNullOrUndefined().toMaybeObjectType();
    if (objectType == null) {
      return "";
    }
    FunctionType constructor = objectType.getConstructor();
    return constructor == null ? "" : NodeUtil.getSourceName(constructor.getSource());
  }

  @Override
  public void process(Node externs, Node root) {
    NodeTraversal.traverse(compiler, root, this);
  }
}
