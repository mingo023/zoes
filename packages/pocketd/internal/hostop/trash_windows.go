package hostop

import "errors"

func sameDevice(a, b string) (bool, error) {
	return false, errors.ErrUnsupported
}
