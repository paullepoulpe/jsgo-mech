/*
 * Copyright 2026 The Closure Compiler Authors.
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

import static com.google.common.truth.Truth.assertThat;

import org.junit.Test;
import org.junit.runner.RunWith;
import org.junit.runners.JUnit4;

/** Tests that {@link AstNodeWriter} writes the bytes that an AstNode message has. */
@RunWith(JUnit4.class)
public final class AstNodeWriterTest {

  private static final int[] SIZES = {0, 1, 125, 126, 127, 128, 129, 16380, 16383, 16384, 70000};

  private static OptimizationJsdoc jsdocOfSize(int count) {
    OptimizationJsdoc.Builder jsdoc = OptimizationJsdoc.newBuilder();
    for (int i = 0; i < count; i++) {
      jsdoc.addKind(JsdocTag.JSDOC_NO_INLINE);
    }
    return jsdoc.build();
  }

  @Test
  public void childOfAnySize() {
    for (int size : SIZES) {
      OptimizationJsdoc jsdoc = jsdocOfSize(size);
      AstNode child = AstNode.newBuilder().setKind(NodeKind.IDENTIFIER).setJsdoc(jsdoc).build();
      AstNode expected =
          AstNode.newBuilder().addChild(child).addChild(child).setSourceFile(3).build();
      for (int lengthSize = 1; lengthSize <= 3; lengthSize++) {
        AstNodeWriter writer = new AstNodeWriter();
        for (int i = 0; i < 2; i++) {
          int start = writer.startMessage(AstNode.CHILD_FIELD_NUMBER, lengthSize);
          writer.writeVarint(AstNode.KIND_FIELD_NUMBER, child.getKind().getNumber());
          writer.writeBytes(AstNode.JSDOC_FIELD_NUMBER, jsdoc.toByteArray());
          writer.endMessage(start, lengthSize);
        }
        writer.writeVarint(AstNode.SOURCE_FILE_FIELD_NUMBER, 3);
        assertThat(writer.toByteString()).isEqualTo(expected.toByteString());
      }
    }
  }

  @Test
  public void extremeValues() {
    for (int value : new int[] {1, -1, 63, 64, -64, -65, Integer.MAX_VALUE, Integer.MIN_VALUE}) {
      AstNode expected =
          AstNode.newBuilder()
              .setDoubleValue(value / 3.0)
              .setRelativeLine(value)
              .setBooleanProperties(value * 5L)
              .setType(value)
              .build();
      AstNodeWriter writer = new AstNodeWriter();
      writer.writeVarint(AstNode.KIND_FIELD_NUMBER, 1);
      writer.clear();
      writer.writeDouble(AstNode.DOUBLE_VALUE_FIELD_NUMBER, value / 3.0);
      writer.writeVarint(AstNode.RELATIVE_LINE_FIELD_NUMBER, AstNodeWriter.encodeZigZag(value));
      writer.writeVarint(AstNode.BOOLEAN_PROPERTIES_FIELD_NUMBER, value * 5L);
      writer.writeVarint(AstNode.TYPE_FIELD_NUMBER, value);
      assertThat(writer.toByteString()).isEqualTo(expected.toByteString());
    }
  }
}
