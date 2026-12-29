package main
import ("encoding/json"; "fmt"; "os"; "strconv")
func fib(n int64) int64 { if n<2 {return n}; return fib(n-1)+fib(n-2) }
func main() {
    get := func(k string) int64 { v,e:=strconv.ParseInt(os.Getenv(k),10,64); if e!=nil {panic(e)}; return v }
    rounds,n,f,seed:=get("BENCH_ROUNDS"),get("BENCH_N"),get("BENCH_FIB"),get("BENCH_SEED")
    var total int64
    for r:=int64(0); r<rounds; r++ {
        var sum int64
        for i:=int64(0); i<n; i++ {sum+=i}
        var a [8]int64
        for i:=range a {a[i]=seed-int64(i)}
        for j:=0;j<8;j++ {for k:=0;k<7-j;k++ {if a[k]>a[k+1] {a[k],a[k+1]=a[k+1],a[k]}}}
        var weighted int64
        for i,x:=range a {weighted+=int64(i+1)*x}
        encoded,e:=json.Marshal("ab"+"cd"); if e!=nil {panic(e)}
        var number int64
        if e=json.Unmarshal([]byte("42"), &number); e!=nil {panic(e)}
        total+=fib(f)+sum+weighted+int64(len(encoded))+number
    }
    fmt.Println(total)
}
