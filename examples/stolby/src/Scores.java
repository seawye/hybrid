package stolby;

import java.util.*;
import java.nio.file.*;
import java.io.IOException;
import static java.nio.file.StandardCopyOption.*;

final class Scores {
    record Score(String name, int wins) {}
    private final Map<UUID, Score> scores = new HashMap<>();
    private final Path file;

    Scores(Path file) throws IOException {
        this.file = file;
        if (!Files.exists(file)) return;
        for (String row : Files.readAllLines(file)) {
            String[] parts = row.split("\\t");
            scores.put(UUID.fromString(parts[0]), new Score(parts[1], Integer.parseInt(parts[2])));
        }
    }

    int wins(UUID id) {
        var score = scores.get(id);
        return score == null ? 0 : score.wins;
    }

    void win(UUID id, String name) {
        scores.put(id, new Score(name, wins(id)+1));
    }

    List<Score> top() {
        return scores.values().stream()
            .sorted(Comparator.comparingInt(Score::wins).reversed().thenComparing(Score::name))
            .limit(10).toList();
    }

    void save() throws IOException {
        Path tmp = file.resolveSibling("wins.tmp");
        var data = new StringBuilder();
        scores.forEach((id, s) -> data.append(id).append('\t').append(s.name)
            .append('\t').append(s.wins).append('\n'));
        Files.writeString(tmp, data);
        try { Files.move(tmp, file, ATOMIC_MOVE, REPLACE_EXISTING); }
        catch (AtomicMoveNotSupportedException e) { Files.move(tmp, file, REPLACE_EXISTING); }
    }
}
