/*
 * Copyright 2008 The Closure Compiler Authors.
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

import com.google.javascript.jscomp.ControlFlowGraph.Branch;
import com.google.javascript.jscomp.base.Tri;
import com.google.javascript.jscomp.graph.Annotatable;
import com.google.javascript.jscomp.graph.DiGraph.DiGraphNode;
import com.google.javascript.jscomp.graph.GraphNode;
import com.google.javascript.jscomp.graph.GraphReachability;
import com.google.javascript.jscomp.graph.GraphReachability.EdgeTuple;
import com.google.javascript.rhino.Node;
import java.util.ArrayDeque;

/**
 * Use {@link ControlFlowGraph} and {@link GraphReachability} to inform user about unreachable code.
 */
class CheckUnreachableCode extends NodeTraversal.AbstractCfgCallback {

  static final DiagnosticType UNREACHABLE_CODE = DiagnosticType.warning(
      "JSC_UNREACHABLE_CODE", "unreachable code");

  private final AbstractCompiler compiler;

  /** For each open scope that has a control flow graph: whether it has a node to report. */
  private final ArrayDeque<Boolean> hasUnreachableNodes = new ArrayDeque<>();

  CheckUnreachableCode(AbstractCompiler compiler) {
    this.compiler = compiler;
  }

  @Override
  public void enterScopeWithCfg(NodeTraversal t) {
    Node root = t.getScopeRoot();
    if (NodeUtil.isValidCfgRoot(root)) {
      hasUnreachableNodes.push(
          !NodeUtil.isStraightLineFunction(root) && initScope(getControlFlowGraph(compiler)));
    }
  }

  @Override
  public void exitScopeWithCfg(NodeTraversal t) {
    if (NodeUtil.isValidCfgRoot(t.getScopeRoot())) {
      hasUnreachableNodes.pop();
    }
  }

  @Override
  public boolean shouldTraverse(NodeTraversal t, Node n, Node parent) {
    if (!hasUnreachableNodes.peek()) {
      return true;
    }
    ControlFlowGraph<Node> cfg = getControlFlowGraph(compiler);
    GraphNode<Node, Branch> gNode = cfg.getNode(n);
    if (gNode != null && isUnreachable(gNode)) {
      compiler.report(JSError.make(n, UNREACHABLE_CODE));
      // From now on, we are going to assume the user fixed the error and not
      // give more warning related to code section reachable from this node.
      new GraphReachability<>(cfg).recompute(n);

      // Saves time by not traversing children.
      return false;
    }
    return true;
  }

  /** Whether the node is unreachable and to be reported. */
  private static boolean isUnreachable(GraphNode<Node, Branch> gNode) {
    if (Annotatable.getAnnotation(gNode) == GraphReachability.REACHABLE) {
      return false;
    }
    Node n = gNode.getValue();
    // Only report error when there are some line number informations.
    // There are synthetic nodes with no line number informations, nodes
    // introduce by other passes (although not likely since this pass should
    // be executed early) or some rhino bug.
    return n != null
        && n.getLineno() != -1
        // Allow spurious semi-colons and spurious breaks.
        && !n.isEmpty()
        && !n.isBreak();
  }

  /** Computes which nodes are reachable; returns whether there is one to report. */
  private static boolean initScope(ControlFlowGraph<Node> controlFlowGraph) {
    new GraphReachability<>(controlFlowGraph, CheckUnreachableCode::isReachable)
        .compute(controlFlowGraph.getEntry().getValue());
    for (DiGraphNode<Node, Branch> gNode : controlFlowGraph.getNodes()) {
      if (isUnreachable(gNode)) {
        return true;
      }
    }
    return false;
  }

  private static boolean isReachable(EdgeTuple<Node, Branch> input) {
    Branch branch = input.edge;
    if (!branch.isConditional()) {
      return true;
    }
    Node predecessor = input.sourceNode;
    Node condition = NodeUtil.getConditionExpression(predecessor);

    // TODO(user): Handle more complicated expression like true == true,
    // etc....
    if (condition != null) {
      Tri val = NodeUtil.getBooleanValue(condition);
      if (val != Tri.UNKNOWN) {
        return val.toBoolean(true) == (branch == Branch.ON_TRUE);
      }
    }
    return true;
  }
}
