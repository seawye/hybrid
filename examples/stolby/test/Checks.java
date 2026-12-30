package stolby;

import java.nio.file.*;
import java.util.*;

public class Checks {
    public static void main(String[] args) throws Exception {
        for (int radius : new int[]{9,11,13}) for (int n=3;n<=32;n++) {
            var points = Round.pillars(n, radius);
            assert new HashSet<>(points).size()==n;
            for (int i=0;i<n;i++) {
                var p=points.get(i);
                var next=points.get((i+1)%n);
                double r=Math.max(radius,n*0.58);
                assert Math.abs(Math.hypot(p.x(),p.z())-r)<0.71;
                assert Math.abs(Math.hypot(p.x()-next.x(),p.z()-next.z())-2*r*Math.sin(Math.PI/n))<1.42;
            }
        }
        var a=UUID.randomUUID();
        var b=UUID.randomUUID();
        var c=UUID.randomUUID();
        Round r=new Round();
        r.start(List.of(a,b,c),300);
        assert r.remove(a);
        assert !r.remove(a);
        assert !r.complete();
        assert r.remove(c);
        assert r.complete() && r.winner().equals(b);
        r.end(5);
        assert r.alive.isEmpty() && !r.remove(b);
        r.start(List.of(a,b,c),1);
        r.seconds--;
        assert r.complete() && r.winner()==null;
        var tmp=Files.createTempDirectory(Path.of("build"),"scores-");
        var file=tmp.resolve("wins.tsv");
        Scores scores = new Scores(file);
        scores.win(b,"Beta");
        scores.win(a,"Alpha");
        scores.win(b,"Name");
        scores.save();
        scores=new Scores(file);
        assert scores.wins(b)==2 && scores.wins(c)==0;
        assert scores.top().get(0).name().equals("Name");
        for (int i=0;i<12;i++) scores.win(UUID.randomUUID(),"Player"+i);
        assert scores.top().size()==10;
        Files.delete(file);
        Files.delete(tmp);
        System.out.println("Stolby geometry, survival, draw and ranking checks passed");
    }
}
