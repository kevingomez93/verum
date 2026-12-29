package main
import ("fmt"; "net"; "net/http"; "os"; "context")
func main() {
    l,e:=net.Listen("tcp","127.0.0.1:0"); if e!=nil {panic(e)}
    stop:=make(chan struct{})
    var serial = make(chan struct{},1)
    serial<-struct{}{}
    mux:=http.HandlerFunc(func(w http.ResponseWriter,r *http.Request) {
        <-serial; defer func(){serial<-struct{}{}}()
        w.Header().Set("Content-Type","application/json"); w.Header().Set("x-service","verum")
        if r.URL.Path=="/shutdown" {fmt.Fprint(w,"{\"stopping\":true}"); close(stop); return}
        fmt.Fprint(w,"{\"ok\":true}")
    })
    server:=&http.Server{Handler:mux, DisableGeneralOptionsHandler:true}
    fmt.Println(l.Addr())
    go server.Serve(l)
    <-stop
    server.Shutdown(context.Background())
    _=os.Stdout.Sync()
}
