// Package frame is the host line's framing: a 4-byte big-endian stream id, a
// 1-byte kind and the payload.
package frame

import (
	"encoding/binary"
	"errors"
)

type Kind byte

const (
	Open  Kind = 0
	Data  Kind = 1
	Close Kind = 2
)

const headerLen = 5

var ErrShort = errors.New("frame shorter than its 5-byte header")

func Encode(stream uint32, kind Kind, payload []byte) []byte {
	b := make([]byte, headerLen+len(payload))
	binary.BigEndian.PutUint32(b, stream)
	b[4] = byte(kind)
	copy(b[headerLen:], payload)
	return b
}

func Decode(b []byte) (stream uint32, kind Kind, payload []byte, err error) {
	if len(b) < headerLen {
		return 0, 0, nil, ErrShort
	}
	return binary.BigEndian.Uint32(b), Kind(b[4]), b[headerLen:], nil
}
