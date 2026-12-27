package app.beside.phone;

import android.app.UiModeManager;
import android.content.Context;
import android.content.SharedPreferences;
import android.net.LocalServerSocket;
import android.net.LocalSocket;
import android.os.Build;
import android.os.Process;
import android.os.SystemClock;
import android.util.Log;
import java.io.BufferedOutputStream;
import java.io.BufferedReader;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.FilterInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.net.InetAddress;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.function.LongConsumer;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * Talks to Beside on the PC. The PC connects through adb, so the connection is already paired and
 * encrypted. The first byte of a connection says what it is for. Only DirectSender opens a network
 * port, for the length of one file.
 */
final class PcLink {
    static final PcLink INSTANCE = new PcLink();

    private static final String TAG = "Beside";
    private static final String SOCKET_NAME = "app.beside.phone";
    private static final int PURPOSE_EVENTS = 'E';
    private static final int PURPOSE_FILE = 'F';
    private static final int PURPOSE_DIRECT_FILE = 'D';
    private static final int PURPOSE_PICTURE = 'P';
    private static final int PURPOSE_ICONS = 'I';
    private static final int MAX_PICTURE_BYTES = 64 << 20;
    private static final int CHUNK_BYTES = 64 << 10;
    private static final int CONNECTION_WAIT_MILLIS = 8000;
    private static final int CONNECTION_CHECK_MILLIS = 100;
    /** Tells the PC what this app understands. From 2 on: the name of the PC. From 3 on: forgetting it.
     *  From 4 on: answering and ending calls, and clearing notifications. */
    private static final int VERSION = 4;
    private static final String PAUSED = "paused";
    private static final String PC_NAME = "pc_name";

    private final ExecutorService sender = Executors.newSingleThreadExecutor();
    private final Map<Integer, InputStream> offeredFiles = new ConcurrentHashMap<>();
    /** Starts from the clock, so numbers in the saved history are not used again. */
    private final AtomicInteger nextId = new AtomicInteger((int) (System.currentTimeMillis() / 1000));
    private volatile LocalSocket events;
    private volatile History history;
    private boolean started;
    private volatile SharedPreferences saved;
    /** The user disconnected. Nothing goes to the PC until they connect again. */
    private volatile boolean paused;
    private volatile int timesForgotten;
    private Context application;
    private PhoneUse phoneUse;

    private PcLink() {}

    synchronized void start(Context context) {
        if (started) {
            return;
        }
        started = true;
        application = context.getApplicationContext();
        history = History.get(application);
        saved = application.getSharedPreferences("link", Context.MODE_PRIVATE);
        paused = saved.getBoolean(PAUSED, false);
        phoneUse = new PhoneUse(application);
        new Thread(() -> acceptConnections(application), "beside-link").start();
    }

    /** The PC needs a few seconds to come back after Android has restarted Beside. */
    boolean awaitConnection() {
        long deadline = System.nanoTime() + CONNECTION_WAIT_MILLIS * 1_000_000L;
        while (!paused && !isConnected() && System.nanoTime() < deadline) {
            SystemClock.sleep(CONNECTION_CHECK_MILLIS);
        }
        return isConnected();
    }

    boolean isPaused() {
        return paused;
    }

    /** Ends the connection, and refuses the PC until connect is called. */
    void disconnect() {
        setPaused(true);
        sayLast("paused");
    }

    /** Both devices forget each other. A PC that is away finds out when it comes back. */
    void forget() {
        sayLast("forget");
        startOver();
    }

    /** The PC has already forgotten this phone, so there is nobody left to tell. */
    void forgottenByPc() {
        LocalSocket pc = events;
        events = null;
        startOver();
        sender.execute(() -> {
            try {
                if (pc != null) {
                    pc.shutdownInput();
                    pc.shutdownOutput();
                }
            } catch (IOException alreadyGone) {
                Log.i(TAG, "The PC was already gone");
            }
        });
    }

    /** Goes up whenever Beside became as new, so that an open page can follow. */
    int timesForgotten() {
        return timesForgotten;
    }

    /** Makes Beside as it was before its first PC. */
    private void startOver() {
        paused = false;
        saved.edit().clear().apply();
        history.forget();
        new Choices(application).forget();
        application.getSharedPreferences("settings", Context.MODE_PRIVATE).edit().clear().apply();
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            application.getSystemService(UiModeManager.class).setApplicationNightMode(UiModeManager.MODE_NIGHT_AUTO);
        }
        timesForgotten++;
    }

    private void sayLast(String type) {
        LocalSocket pc = events;
        sender.execute(() -> {
            if (pc != null) {
                sayLast(pc, type);
            }
        });
    }

    /** The PC tries every few seconds, so it can take a moment. */
    void connect() {
        setPaused(false);
    }

    private void setPaused(boolean paused) {
        this.paused = paused;
        saved.edit().putBoolean(PAUSED, paused).apply();
    }

    private static void sayLast(LocalSocket pc, String type) {
        try {
            pc.getOutputStream().write(("{\"type\":\"" + type + "\"}\n").getBytes(StandardCharsets.UTF_8));
            pc.shutdownOutput();
            pc.shutdownInput();
        } catch (IOException alreadyGone) {
            Log.i(TAG, "The PC was already gone");
        }
    }

    /** The PC's model, or an empty text before the first connection. */
    String pcName() {
        return saved.getString(PC_NAME, "");
    }

    static String phoneName() {
        boolean saysMaker = Build.MODEL.regionMatches(true, 0, Build.MANUFACTURER, 0, Build.MANUFACTURER.length());
        if (saysMaker || Build.MANUFACTURER.equalsIgnoreCase("google")) {
            return Build.MODEL;
        }
        return Build.MANUFACTURER.substring(0, 1).toUpperCase(Locale.ROOT) + Build.MANUFACTURER.substring(1) + " " + Build.MODEL;
    }

    boolean isConnected() {
        return events != null && !paused;
    }

    void send(JSONObject event) {
        sender.execute(() -> {
            LocalSocket pc = events;
            if (pc == null) {
                return;
            }
            try {
                OutputStream out = pc.getOutputStream();
                out.write((event + "\n").getBytes(StandardCharsets.UTF_8));
                out.flush();
            } catch (IOException disconnected) {
                Log.i(TAG, "PC disconnected while sending");
            }
        });
    }

    /** Tells the PC a file is ready. The PC then fetches it over its own connection. */
    int offerFile(String name, long size, InputStream content) throws JSONException {
        int id = nextId.getAndIncrement();
        history.add(id, name, size);
        offeredFiles.put(id, new CountedStream(content, bytes -> history.move(id, bytes)));
        send(new JSONObject().put("type", "file").put("id", id).put("name", name).put("size", size));
        return id;
    }

    int sendText(String text) throws JSONException {
        int id = nextId.getAndIncrement();
        history.add(id, "Text", -1);
        send(new JSONObject().put("type", "text").put("id", id).put("text", text));
        return id;
    }

    /** Tells how much of a file has been read. */
    private static final class CountedStream extends FilterInputStream {
        private final LongConsumer counter;

        CountedStream(InputStream content, LongConsumer counter) {
            super(content);
            this.counter = counter;
        }

        @Override
        public int read(byte[] buffer, int offset, int length) throws IOException {
            int count = super.read(buffer, offset, length);
            if (count > 0) {
                counter.accept(count);
            }
            return count;
        }
    }

    private void acceptConnections(Context context) {
        try (LocalServerSocket server = new LocalServerSocket(SOCKET_NAME)) {
            while (true) {
                LocalSocket socket = server.accept();
                new Thread(() -> serve(context, socket), "beside-connection").start();
            }
        } catch (IOException error) {
            Log.e(TAG, "Cannot listen for the PC", error);
        }
    }

    private void serve(Context context, LocalSocket socket) {
        try (socket) {
            if (!comesFromAdb(socket)) {
                return;
            }
            DataInputStream in = new DataInputStream(socket.getInputStream());
            switch (in.read()) {
                case PURPOSE_EVENTS:
                    serveEvents(socket, in);
                    break;
                case PURPOSE_FILE:
                    sendFile(in.readInt(), new DataOutputStream(socket.getOutputStream()));
                    break;
                case PURPOSE_DIRECT_FILE:
                    sendFileDirectly(in.readInt(), in.readUTF(), new DataOutputStream(socket.getOutputStream()));
                    break;
                case PURPOSE_PICTURE:
                    receivePicture(context, in, socket.getOutputStream());
                    break;
                case PURPOSE_ICONS:
                    AppIcons.sendAll(context, new DataOutputStream(new BufferedOutputStream(socket.getOutputStream())));
                    break;
                default:
                    break;
            }
        } catch (IOException | JSONException | GeneralSecurityException error) {
            Log.w(TAG, "Connection ended", error);
        }
    }

    /** Other apps on the phone can reach this socket too, so accept only adb. */
    private static boolean comesFromAdb(LocalSocket socket) throws IOException {
        int uid = socket.getPeerCredentials().getUid();
        return uid == Process.SHELL_UID || uid == Process.ROOT_UID;
    }

    /** Sends events for as long as the PC stays, and reads what became of each file. */
    private void serveEvents(LocalSocket socket, InputStream in) throws IOException, JSONException {
        if (paused) {
            sayLast(socket, "paused");
            return;
        }
        events = socket;
        send(new JSONObject().put("type", "hello").put("version", VERSION).put("new", pcName().isEmpty()));
        NotificationForwarder.sendCurrent();
        phoneUse.tell();
        try {
            BufferedReader replies = new BufferedReader(new InputStreamReader(in, StandardCharsets.UTF_8));
            String line;
            while ((line = replies.readLine()) != null) {
                JSONObject reply = new JSONObject(line);
                String type = reply.optString("type");
                if (type.equals("pc")) {
                    saved.edit().putString(PC_NAME, reply.getString("name")).apply();
                    send(new JSONObject().put("type", "met"));
                    continue;
                }
                if (type.equals("clear")) {
                    NotificationForwarder.clear(reply.getString("key"));
                    continue;
                }
                if (type.equals("answer")) {
                    NotificationForwarder.answerCall(reply.getString("key"));
                    continue;
                }
                if (type.equals("end")) {
                    NotificationForwarder.endCall(reply.getString("key"));
                    continue;
                }
                History.State state = reply.getBoolean("ok") ? History.State.SENT : History.State.FAILED;
                forgetOfferedFile(reply.getInt("id"));
                history.finish(reply.getInt("id"), state, reply.optString("place"));
            }
        } finally {
            if (events == socket || events == null) {
                events = null;
                forgetOfferedFiles();
            }
        }
    }

    private void forgetOfferedFiles() {
        offeredFiles.keySet().forEach(this::forgetOfferedFile);
        history.failUnfinished();
    }

    /** Closes a file that the PC did not fetch. */
    private void forgetOfferedFile(int id) {
        InputStream content = offeredFiles.remove(id);
        try {
            if (content != null) {
                content.close();
            }
        } catch (IOException alreadyGone) {
            Log.i(TAG, "A file that was not sent is already closed");
        }
    }

    /** Sends length-prefixed chunks and a final empty one, so the PC can tell a complete file. */
    private void sendFile(int id, DataOutputStream out) throws IOException {
        InputStream offered = offeredFiles.remove(id);
        if (offered == null) {
            return;
        }
        try (InputStream content = offered) {
            byte[] chunk = new byte[CHUNK_BYTES];
            int length;
            while ((length = content.read(chunk)) != -1) {
                if (length > 0) {
                    out.writeInt(length);
                    out.write(chunk, 0, length);
                }
            }
            out.writeInt(0);
            out.flush();
        }
    }

    /** Keeps the file available until the PC has connected, so it can still ask for the other route. */
    private void sendFileDirectly(int id, String wifiAddress, DataOutputStream reply) throws IOException, GeneralSecurityException {
        if (!offeredFiles.containsKey(id)) {
            reply.writeInt(0);
            return;
        }
        try (DirectSender sender = new DirectSender(InetAddress.getByName(wifiAddress))) {
            reply.writeInt(sender.port());
            reply.write(sender.token);
            reply.write(sender.key);
            reply.flush();
            try (Socket pc = sender.accept(); InputStream content = offeredFiles.remove(id)) {
                if (content != null) {
                    sender.send(content, pc);
                }
            }
        }
    }

    private static void receivePicture(Context context, DataInputStream in, OutputStream reply) throws IOException {
        int length = in.readInt();
        if (length <= 0 || length > MAX_PICTURE_BYTES) {
            throw new IOException("Unexpected picture size " + length);
        }
        byte[] png = new byte[length];
        in.readFully(png);
        ClipboardPictures.copy(context, png);
        reply.write(1);
        reply.flush();
    }
}
