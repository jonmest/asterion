import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse.BodyHandlers;
import java.time.Duration;
import java.util.Arrays;
import java.util.Scanner;

/** Ask <url>: the same as `ask.mjs` with the client of the JDK, which is stricter than most. */
public class Ask {
  private static final HttpClient CLIENT =
      HttpClient.newBuilder().followRedirects(HttpClient.Redirect.NORMAL).build();

  private static String ask(String url, String method, int size) {
    var body = new byte[size];
    Arrays.fill(body, (byte) 'A');
    var publisher =
        method.equals("POST")
            ? HttpRequest.BodyPublishers.ofByteArray(body)
            : HttpRequest.BodyPublishers.noBody();
    var request =
        HttpRequest.newBuilder(URI.create(url))
            .timeout(Duration.ofSeconds(20))
            .method(method, publisher)
            .build();
    try {
      var answer = CLIENT.send(request, BodyHandlers.ofByteArray());
      return answer.statusCode() + " " + answer.body().length;
    } catch (Exception error) {
      return "broken off";
    }
  }

  public static void main(String[] arguments) {
    var lines = new Scanner(System.in);
    while (lines.hasNextLine()) {
      var line = lines.nextLine();
      var parts = line.split(" ");
      var first = ask(arguments[0] + parts[0], parts[1], Integer.parseInt(parts[2]));
      System.out.println(line + ": " + first + ", then " + ask(arguments[0] + "/hello", "GET", 0));
    }
  }
}
