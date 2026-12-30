package main

import (
	"benchmarks/shared"
	"fmt"
	"sync"
)

type total struct {
	sync.Mutex
	sum int64
}

func (t *total) add(number int64) {
	t.Lock()
	defer t.Unlock()
	t.sum += number
}

func main() {
	times := int64(shared.Size())
	shared.Run(func() string {
		var t total
		var group sync.WaitGroup
		for range 100 {
			group.Add(1)
			go func() {
				defer group.Done()
				for number := range times {
					t.add(number % 7)
				}
			}()
		}
		group.Wait()
		return fmt.Sprint(t.sum)
	})
}
