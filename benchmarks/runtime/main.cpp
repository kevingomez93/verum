#include <array>
#include <cstdlib>
#include <iostream>
#include <string>
#include <charconv>
#include <stdexcept>
long long fib(long long n) { return n<2 ? n : fib(n-1)+fib(n-2); }
long long get(const char* k) { return std::stoll(std::getenv(k)); }
int main() {
    auto rounds=get("BENCH_ROUNDS"), n=get("BENCH_N"), f=get("BENCH_FIB"), seed=get("BENCH_SEED");
    long long total=0;
    for(long long r=0;r<rounds;r++) {
        long long sum=0; for(long long i=0;i<n;i++) sum+=i;
        std::array<long long,8> a{}; for(int i=0;i<8;i++) a[i]=seed-i;
        for(int j=0;j<8;j++) for(int k=0;k<7-j;k++) if(a[k]>a[k+1]) std::swap(a[k],a[k+1]);
        long long weighted=0; for(int i=0;i<8;i++) weighted+=(i+1)*a[i];
        std::string encoded="\"" + std::string("ab")+"cd\"";
        long long number=0; const std::string raw="42";
        if(std::from_chars(raw.data(),raw.data()+raw.size(),number).ec!=std::errc{}) throw std::runtime_error("json number");
        total+=fib(f)+sum+weighted+encoded.size()+number;
    }
    std::cout<<total<<"\n";
}
