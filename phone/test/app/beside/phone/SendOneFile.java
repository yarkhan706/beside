package app.beside.phone;

import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetAddress;
import java.net.Socket;
import java.nio.ByteBuffer;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.GeneralSecurityException;

/** Runs the phone's sending code on a PC. Arguments: the file to send, and where to write the secrets. */
final class SendOneFile {
    public static void main(String[] arguments) throws IOException, GeneralSecurityException {
        Path secrets = Path.of(arguments[1]);
        Path unfinished = Path.of(arguments[1] + ".new");
        try (DirectSender sender = new DirectSender(InetAddress.getLoopbackAddress())) {
            try (OutputStream out = Files.newOutputStream(unfinished)) {
                out.write(ByteBuffer.allocate(4).putInt(sender.port()).array());
                out.write(sender.token);
                out.write(sender.key);
            }
            Files.move(unfinished, secrets);
            sendAfterStranger(sender, Path.of(arguments[0]));
        }
    }

    private static void sendAfterStranger(DirectSender sender, Path file) throws IOException, GeneralSecurityException {
        try (Socket stranger = new Socket(InetAddress.getLoopbackAddress(), sender.port())) {
            stranger.getOutputStream().write(new byte[DirectSender.SECRET_BYTES]);
            try (Socket pc = sender.accept(); InputStream content = Files.newInputStream(file)) {
                sender.send(content, pc);
            }
        }
    }
}
