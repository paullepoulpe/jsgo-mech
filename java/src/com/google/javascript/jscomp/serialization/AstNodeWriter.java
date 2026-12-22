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

import com.google.protobuf.ByteString;
import com.google.protobuf.WireFormat;
import java.util.Arrays;

/**
 * Writes a serialized AstNode in one pass, into one array.
 *
 * <p>A message inside another one has its length in front of it, which is known only once it is
 * written. So a place is left for the length, and what was written is moved if the place does not
 * have the right size.
 */
final class AstNodeWriter {

  private byte[] bytes = new byte[1 << 12];
  private int size = 0;

  /** Makes this writer empty. The array is kept. */
  void clear() {
    size = 0;
  }

  ByteString toByteString() {
    return ByteString.copyFrom(bytes, 0, size);
  }

  static long encodeZigZag(int value) {
    return Integer.toUnsignedLong((value << 1) ^ (value >> 31));
  }

  /** Writes a field of a varint type. A signed value is written in all of its 64 bits. */
  void writeVarint(int fieldNumber, long value) {
    writeTag(fieldNumber, WireFormat.WIRETYPE_VARINT);
    putVarint(value);
  }

  void writeDouble(int fieldNumber, double value) {
    writeTag(fieldNumber, WireFormat.WIRETYPE_FIXED64);
    ensureRoom(8);
    long bits = Double.doubleToRawLongBits(value);
    for (int i = 0; i < 8; i++) {
      bytes[size++] = (byte) (bits >>> (8 * i));
    }
  }

  void writeBytes(int fieldNumber, byte[] value) {
    writeTag(fieldNumber, WireFormat.WIRETYPE_LENGTH_DELIMITED);
    putVarint(value.length);
    ensureRoom(value.length);
    System.arraycopy(value, 0, bytes, size, value.length);
    size += value.length;
  }

  /**
   * Starts a field that is a message: what is written until {@link #endMessage} is its content.
   *
   * @param lengthSize the number of bytes that its length will probably take
   * @return where the content starts, for {@link #endMessage}
   */
  int startMessage(int fieldNumber, int lengthSize) {
    writeTag(fieldNumber, WireFormat.WIRETYPE_LENGTH_DELIMITED);
    ensureRoom(lengthSize);
    size += lengthSize;
    return size;
  }

  void endMessage(int start, int lengthSize) {
    int length = size - start;
    int actualLengthSize = 1;
    for (int rest = length >>> 7; rest != 0; rest >>>= 7) {
      actualLengthSize++;
    }
    int actualStart = start - lengthSize + actualLengthSize;
    if (actualStart != start) {
      ensureRoom(Math.max(0, actualStart - start));
      System.arraycopy(bytes, start, bytes, actualStart, length);
    }
    size = start - lengthSize;
    putVarint(length);
    size += length;
  }

  private void writeTag(int fieldNumber, int wireType) {
    putVarint((fieldNumber << 3) | wireType);
  }

  private void putVarint(long value) {
    ensureRoom(10);
    while ((value & ~0x7FL) != 0) {
      bytes[size++] = (byte) (value | 0x80);
      value >>>= 7;
    }
    bytes[size++] = (byte) value;
  }

  private void ensureRoom(int count) {
    if (bytes.length - size < count) {
      bytes = Arrays.copyOf(bytes, Math.max(2 * bytes.length, size + count));
    }
  }
}
