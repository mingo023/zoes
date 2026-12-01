package frame

import (
	"bytes"
	"testing"
)

func TestADecodedFrameHoldsWhatWasEncoded(t *testing.T) {
	for _, kind := range []Kind{Open, Data, Close} {
		b := Encode(0xDEADBEEF, kind, []byte("payload"))
		stream, k, payload, err := Decode(b)
		if err != nil || stream != 0xDEADBEEF || k != kind || !bytes.Equal(payload, []byte("payload")) {
			t.Fatalf("kind %d: got %x %d %q %v", kind, stream, k, payload, err)
		}
	}
}

func TestTheStreamIdIsFourBytesBigEndianThenOneKindByte(t *testing.T) {
	got := Encode(0x01020304, Data, []byte{9})
	if want := []byte{1, 2, 3, 4, 1, 9}; !bytes.Equal(got, want) {
		t.Fatalf("got %v, want %v", got, want)
	}
}

func TestAnOpenFrameNeedsNoPayload(t *testing.T) {
	stream, kind, payload, err := Decode(Encode(7, Open, nil))
	if err != nil || stream != 7 || kind != Open || len(payload) != 0 {
		t.Fatalf("got %d %d %q %v", stream, kind, payload, err)
	}
}

func TestAFrameShorterThanItsHeaderIsRefused(t *testing.T) {
	for n := range 5 {
		if _, _, _, err := Decode(make([]byte, n)); err != ErrShort {
			t.Fatalf("%d bytes: err %v", n, err)
		}
	}
}
