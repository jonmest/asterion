package main

import (
	"bufio"
	"fmt"
	"os"
)

func main() {
	fmt.Println("hello")
	bufio.NewReader(os.Stdin).ReadString('\n')
}
