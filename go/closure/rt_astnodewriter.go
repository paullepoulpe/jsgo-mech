package closure

import (
	"encoding/binary"
	"math"
	"slices"
)

// AstNodeWriter is the port of the Java class of prep 35 (post-flip): it writes a serialized AstNode in
// one pass, into one array. A message inside another one has its length in front of it, which is known
// only once it is written. So a place is left for the length, and what was written is moved if the place
// does not have the right size.
type AstNodeWriter struct{ bytes []byte }

func (this *AstNodeWriter) clear() { this.bytes = this.bytes[:0] }

func (this *AstNodeWriter) toByteString() *ByteString {
	return &ByteString{b_: slices.Clone(this.bytes)}
}

func AstNodeWriter_encodeZigZag(value int32) int64 {
	return int64(uint32((value << 1) ^ (value >> 31)))
}

func (this *AstNodeWriter) writeVarint(fieldNumber int32, value int64) {
	this.bytes = pbAppendVarint_(this.bytes, uint64(fieldNumber)<<3)
	this.bytes = pbAppendVarint_(this.bytes, uint64(value))
}

func (this *AstNodeWriter) writeDouble(fieldNumber int32, value float64) {
	this.bytes = pbAppendVarint_(this.bytes, uint64(fieldNumber)<<3|1)
	this.bytes = binary.LittleEndian.AppendUint64(this.bytes, math.Float64bits(value))
}

func (this *AstNodeWriter) writeBytes(fieldNumber int32, value []byte) {
	this.bytes = pbAppendVarint_(this.bytes, uint64(fieldNumber)<<3|2)
	this.bytes = append(pbAppendVarint_(this.bytes, uint64(len(value))), value...)
}

func (this *AstNodeWriter) startMessage(fieldNumber int32, lengthSize int32) int32 {
	this.bytes = pbAppendVarint_(this.bytes, uint64(fieldNumber)<<3|2)
	for ; lengthSize > 0; lengthSize-- {
		this.bytes = append(this.bytes, 0)
	}
	return int32(len(this.bytes))
}

func (this *AstNodeWriter) endMessage(start int32, lengthSize int32) {
	var room [10]byte
	length := pbAppendVarint_(room[:0], uint64(len(this.bytes)-int(start)))
	if int(lengthSize) == len(length) {
		copy(this.bytes[start-lengthSize:], length)
		return
	}
	this.bytes = slices.Replace(this.bytes, int(start-lengthSize), int(start), length...)
}
