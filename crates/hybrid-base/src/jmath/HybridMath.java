// The helper behind `hybrid_base::jmath::JavaMath`: answers `java.lang.Math` calls with the
// JVM's own implementation. Reads requests from stdin (one function byte, then the raw
// big-endian doubles `x` and `y`) and writes the raw bits of each result; flushes once no more
// input waits. Exits at the end of the input.
//
// `HybridMath.class` next to it is this file compiled with `javac --release 8 -g:none`.

import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;

public final class HybridMath {
    public static void main(String[] args) throws IOException {
        DataInputStream in = new DataInputStream(new BufferedInputStream(System.in));
        DataOutputStream out = new DataOutputStream(new BufferedOutputStream(System.out));
        for (;;) {
            int function = in.read();
            if (function < 0) {
                return;
            }
            double x = in.readDouble();
            double y = in.readDouble();
            out.writeDouble(call(function, x, y));
            if (in.available() == 0) {
                out.flush();
            }
        }
    }

    // The numbers of `hybrid_base::jmath::JavaFn`.
    private static double call(int function, double x, double y) {
        switch (function) {
            case 0: return Math.sin(x);
            case 1: return Math.cos(x);
            case 2: return Math.tan(x);
            case 3: return Math.tanh(x);
            case 4: return Math.exp(x);
            case 5: return Math.log(x);
            case 6: return Math.log10(x);
            case 7: return Math.pow(x, y);
            case 8: return Math.cbrt(x);
            default: return Double.NaN;
        }
    }
}
