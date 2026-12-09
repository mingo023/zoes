//go:build !darwin

package awake

import "context"

// none holds nothing, for hosts with no sleep holder.
type none struct{}

func (none) Hold(context.Context, string) error { return nil }
func (none) Release() error                     { return nil }
