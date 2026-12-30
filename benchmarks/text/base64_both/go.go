package main

import (
	"benchmarks/shared"
	"encoding/base64"
	"fmt"
)

func main() {
	var bytes []byte
	for _, number := range shared.Numbers(shared.Size(), 256) {
		bytes = append(bytes, byte(number))
	}
	shared.Run(func() string {
		text := base64.StdEncoding.EncodeToString(bytes)
		back, err := base64.StdEncoding.DecodeString(text)
		if err != nil {
			panic(err)
		}
		return fmt.Sprintf("%d/%d/%d", len(text), len(back), back[len(back)/2])
	})
}
