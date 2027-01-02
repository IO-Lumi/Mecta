package io.lumi.mecta;

import java.io.*;
import java.net.*;
import java.util.concurrent.*;
import org.json.JSONObject;
import static java.nio.charset.StandardCharsets.UTF_8;

// Use the HTTP loopback of the active tunnel, or an isolated, short-lived
// HTTP-only Xray for another route. Never fall back to a direct request.
final class Latency {
    private static final String TARGET = "https://www.gstatic.com/generate_204";
    private final MainActivity owner;
    private final ExecutorService workers = Executors.newFixedThreadPool(2);
    private final ConcurrentHashMap<Long, Job> jobs = new ConcurrentHashMap<>();

    Latency(MainActivity activity) { owner = activity; }

    void measure(JSONObject data) {
        Job job = new Job(data);
        jobs.put(job.key, job);
        workers.execute(job);
    }

    void cancel() {
        for (Job job : jobs.values()) job.cancel();
    }

    void shutdown() {
        cancel();
        workers.shutdownNow();
    }

    private final class Job implements Runnable {
        final JSONObject data;
        final long key;
        volatile Process core;
        volatile HttpURLConnection request;
        volatile boolean cancelled;

        Job(JSONObject command) {
            data = command;
            key = data.optLong("key");
        }

        void cancel() {
            cancelled = true;
            Process child = core;
            if (child != null) child.destroyForcibly();
            HttpURLConnection active = request;
            if (active != null) workers.execute(active::disconnect);
        }

        private void check() throws IOException {
            if (cancelled || (core != null && !core.isAlive())) throw new IOException();
        }

        private int launch(JSONObject config) throws Exception {
            Tunnel.resolveEndpoint(config);
            check();
            int port;
            try (ServerSocket reservation = new ServerSocket(0, 1, InetAddress.getByName("127.0.0.1"))) {
                port = reservation.getLocalPort();
                config.getJSONArray("inbounds").getJSONObject(0).put("port",port);
            }
            String binary = owner.getApplicationInfo().nativeLibraryDir + "/libxray.so";
            core = new ProcessBuilder(binary,"run","-format","json","-config","stdin:")
                .redirectOutput(new File("/dev/null")).redirectError(new File("/dev/null")).start();
            check();
            try (OutputStream stdin = core.getOutputStream()) {
                stdin.write(config.toString().getBytes(UTF_8));
            }
            return port;
        }

        private long fetch(Proxy proxy, String method) throws IOException {
            check();
            HttpURLConnection c = (HttpURLConnection)new URL(TARGET).openConnection(proxy);
            request = c;
            boolean consumed = false;
            try {
                c.setConnectTimeout(5000);
                c.setReadTimeout(5000);
                c.setInstanceFollowRedirects(false);
                c.setUseCaches(false);
                c.setRequestMethod(method);
                c.setRequestProperty("Connection", "keep-alive");
                c.setRequestProperty("Cache-Control", "no-cache");
                check();
                long start = System.nanoTime();
                int status = c.getResponseCode();
                if (method.equals("HEAD") && (status == 405 || status == 501)) return -1;
                if (status != 204) throw new IOException();
                try (InputStream input = c.getInputStream()) {
                    if (input.read() != -1) throw new IOException();
                }
                consumed = true;
                return Math.max(1, TimeUnit.NANOSECONDS.toMillis(System.nanoTime() - start));
            } finally {
                if (!consumed) c.disconnect();
                request = null;
            }
        }

        private long measure(Proxy proxy) throws Exception {
            long until = System.nanoTime() + TimeUnit.SECONDS.toNanos(2);
            String method = "HEAD";
            while (true) {
                try {
                    if (fetch(proxy,method) < 0) {
                        method = "GET";
                        fetch(proxy,method);
                    }
                    break;
                } catch (ConnectException refused) {
                    if (core == null || System.nanoTime() >= until) throw refused;
                    // Only wait on the probe worker, while the local engine starts.
                    if (core.waitFor(30,TimeUnit.MILLISECONDS)) throw refused;
                }
            }
            long measured = fetch(proxy,method);
            return measured < 0 ? fetch(proxy,"GET") : measured;
        }

        @Override public void run() {
            long ms = -1;
            try {
                check();
                int port = data.has("config") ? launch(data.getJSONObject("config")) : data.getInt("port");
                ms = measure(new Proxy(Proxy.Type.HTTP, new InetSocketAddress("127.0.0.1",port)));
            } catch (Exception ignored) {
                // No URLs, credentials or Xray output in error messages.
            } finally {
                if (core != null) core.destroyForcibly();
                jobs.remove(key);
                if (!cancelled) owner.send(22, "{\"key\":" + key + ",\"ms\":" + (ms < 0 ? "null" : ms) + "}");
            }
        }
    }
}
