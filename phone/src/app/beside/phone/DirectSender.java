package app.beside.phone;

import java.io.BufferedOutputStream;
import java.io.Closeable;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.nio.ByteBuffer;
import java.security.GeneralSecurityException;
import java.security.MessageDigest;
import java.security.SecureRandom;
import javax.crypto.Cipher;
import javax.crypto.spec.GCMParameterSpec;
import javax.crypto.spec.SecretKeySpec;

/**
 * Sends one file straight over Wi-Fi, which is much faster than going through adb. The port is open
 * only for this file. The PC gets the token and key over the paired adb connection, so nobody else
 * on the network can fetch, read or change the file.
 */
final class DirectSender implements Closeable {
    static final int SECRET_BYTES = 32;

    private static final int WAIT_MILLIS = 5000;
    private static final int TOKEN_WAIT_MILLIS = 1000;
    private static final int CHUNK_BYTES = 256 << 10;
    private static final int TAG_BITS = 128;
    private static final int NONCE_BYTES = 12;

    final byte[] token = new byte[SECRET_BYTES];
    final byte[] key = new byte[SECRET_BYTES];
    private final ServerSocket server;

    DirectSender(InetAddress address) throws IOException {
        SecureRandom random = new SecureRandom();
        random.nextBytes(token);
        random.nextBytes(key);
        server = new ServerSocket(0, 4, address);
    }

    int port() {
        return server.getLocalPort();
    }

    /** Waits for the PC, ignoring anyone who does not know the token. */
    Socket accept() throws IOException {
        long deadline = System.nanoTime() + WAIT_MILLIS * 1_000_000L;
        while (true) {
            long left = (deadline - System.nanoTime()) / 1_000_000L;
            if (left <= 0) {
                throw new SocketTimeoutException("The PC did not connect directly");
            }
            server.setSoTimeout((int) left);
            Socket socket = server.accept();
            if (knowsToken(socket)) {
                return socket;
            }
            socket.close();
        }
    }

    private boolean knowsToken(Socket socket) {
        try {
            socket.setSoTimeout(TOKEN_WAIT_MILLIS);
            byte[] received = new byte[SECRET_BYTES];
            new DataInputStream(socket.getInputStream()).readFully(received);
            return MessageDigest.isEqual(received, token);
        } catch (IOException stranger) {
            return false;
        }
    }

    /** Each chunk is its length and AES-GCM data. An empty one marks the end of a complete file. */
    void send(InputStream content, Socket socket) throws IOException, GeneralSecurityException {
        DataOutputStream out = new DataOutputStream(new BufferedOutputStream(socket.getOutputStream(), CHUNK_BYTES));
        Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
        SecretKeySpec secret = new SecretKeySpec(key, "AES");
        byte[] chunk = new byte[CHUNK_BYTES];
        long number = 0;
        int length;
        do {
            length = fill(content, chunk);
            // The key is used for one file only, so counting never repeats a nonce.
            byte[] nonce = ByteBuffer.allocate(NONCE_BYTES).putInt(0).putLong(number++).array();
            cipher.init(Cipher.ENCRYPT_MODE, secret, new GCMParameterSpec(TAG_BITS, nonce));
            byte[] sealed = cipher.doFinal(chunk, 0, length);
            out.writeInt(sealed.length);
            out.write(sealed);
        } while (length > 0);
        out.flush();
    }

    private static int fill(InputStream content, byte[] chunk) throws IOException {
        int filled = 0;
        while (filled < chunk.length) {
            int length = content.read(chunk, filled, chunk.length - filled);
            if (length == -1) {
                break;
            }
            filled += length;
        }
        return filled;
    }

    @Override
    public void close() throws IOException {
        server.close();
    }
}
