#include <arpa/inet.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <unistd.h>
#include <iostream>
#include <string>
#include <stdexcept>
int main() {
    int listener=socket(AF_INET,SOCK_STREAM,0);
    if(listener<0) throw std::runtime_error("socket");
    sockaddr_in addr{}; addr.sin_family=AF_INET; addr.sin_addr.s_addr=htonl(INADDR_LOOPBACK);
    if(bind(listener,reinterpret_cast<sockaddr*>(&addr),sizeof(addr)) || listen(listener,128)) throw std::runtime_error("listen");
    socklen_t size=sizeof(addr);
    if(getsockname(listener,reinterpret_cast<sockaddr*>(&addr),&size)) throw std::runtime_error("getsockname");
    std::cout<<"127.0.0.1:"<<ntohs(addr.sin_port)<<std::endl;
    for(;;) {
        int fd=accept(listener,nullptr,nullptr);
        if(fd<0) throw std::runtime_error("accept");
        char buf[8192]; auto n=read(fd,buf,sizeof(buf));
        std::string request(buf,n>0?static_cast<size_t>(n):0);
        bool stop=request.rfind("POST /shutdown ",0)==0;
        std::string body=stop?"{\"stopping\":true}":"{\"ok\":true}";
        std::string response="HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nx-service: verum\r\nContent-Length: "+std::to_string(body.size())+"\r\nConnection: close\r\n\r\n"+body;
        size_t sent=0;
        while(sent<response.size()) { auto count=write(fd,response.data()+sent,response.size()-sent); if(count<=0) break; sent+=count; }
        close(fd);
        if(stop) break;
    }
    close(listener);
}
