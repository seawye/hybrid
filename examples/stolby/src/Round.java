package stolby;

import java.util.*;

final class Round {
    enum Phase { WAITING, COUNTDOWN, RUNNING, BREAK }
    record Pos(int x, int z) {}
    final Set<UUID> alive = new LinkedHashSet<>();
    Phase phase = Phase.WAITING;
    int seconds;
    int elapsed;

    static List<Pos> pillars(int count, int baseRadius) {
        if (count < 3 || count > 50) throw new IllegalArgumentException("3..50 players");
        double radius = Math.max(baseRadius, count * 0.58);
        var points = new ArrayList<Pos>();
        for (int i = 0; i < count; i++) {
            double angle = (Math.PI * 2 * i) / count;
            points.add(new Pos((int)Math.round(radius * Math.cos(angle) + 1e-9),
                               (int)Math.round(radius * Math.sin(angle) + 1e-9)));
        }
        return points;
    }

    void start(Collection<UUID> players, int duration) {
        alive.clear();
        alive.addAll(players);
        if (alive.size() < 3 || alive.size() > 50) throw new IllegalArgumentException();
        phase = Phase.RUNNING;
        elapsed = 0;
        seconds = duration;
    }

    boolean remove(UUID id) {
        return phase == Phase.RUNNING && alive.remove(id);
    }

    boolean complete() {
        return phase == Phase.RUNNING && (alive.size() <= 1 || seconds <= 0);
    }

    UUID winner() {
        return complete() && alive.size() == 1 ? alive.iterator().next() : null;
    }

    void end(int delay) {
        alive.clear();
        phase = Phase.BREAK;
        seconds = delay;
    }
}
