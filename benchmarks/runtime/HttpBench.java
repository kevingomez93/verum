import com.sun.net.httpserver.HttpServer;
import java.net.InetSocketAddress;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.Executors;
public class HttpBench {
    public static void main(String[] args) throws Exception {
        var stop = new CountDownLatch(1);
        var executor = Executors.newSingleThreadExecutor();
        var server = HttpServer.create(new InetSocketAddress("127.0.0.1",0),0);
        server.setExecutor(executor);
        server.createContext("/", exchange -> {
            boolean shutdown = exchange.getRequestURI().getPath().equals("/shutdown");
            byte[] body = (shutdown ? "{\"stopping\":true}" : "{\"ok\":true}").getBytes(StandardCharsets.UTF_8);
            exchange.getResponseHeaders().set("Content-Type","application/json");
            exchange.getResponseHeaders().set("x-service","verum");
            exchange.sendResponseHeaders(200,body.length);
            try (var out=exchange.getResponseBody()) { out.write(body); }
            if (shutdown) stop.countDown();
        });
        server.start();
        System.out.println("127.0.0.1:" + server.getAddress().getPort());
        stop.await();
        server.stop(0);
        executor.shutdown();
    }
}
