package main

import (
	"benchmarks/shared"
	"crypto/sha256"
	"encoding/hex"
)

func main() {
	size := shared.Size()
	shared.Run(func() string {
		bytes := []byte("start")
		for range size {
			digest := sha256.Sum256(bytes)
			bytes = digest[:]
		}
		return hex.EncodeToString(bytes)
	})
}
