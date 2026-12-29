public class Main {
    static long fib(long n) { return n<2 ? n : fib(n-1)+fib(n-2); }
    static long get(String k) { return Long.parseLong(System.getenv(k)); }
    public static void main(String[] args) {
        long rounds=get("BENCH_ROUNDS"), n=get("BENCH_N"), f=get("BENCH_FIB"), seed=get("BENCH_SEED"), total=0;
        for (long r=0;r<rounds;r++) {
            long sum=0; for (long i=0;i<n;i++) sum+=i;
            long[] a=new long[8]; for(int i=0;i<8;i++) a[i]=seed-i;
            for(int j=0;j<8;j++) for(int k=0;k<7-j;k++) if(a[k]>a[k+1]) {long t=a[k];a[k]=a[k+1];a[k+1]=t;}
            long weighted=0; for(int i=0;i<8;i++) weighted+=(i+1)*a[i];
            // The workload uses only the fixed ASCII string and JSON integer scalar.
            String encoded="\"" + ("ab"+"cd") + "\"";
            long number=Long.parseLong("42");
            total+=fib(f)+sum+weighted+encoded.length()+number;
        }
        System.out.println(total);
    }
}
