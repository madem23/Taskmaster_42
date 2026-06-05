from http.server import HTTPServer, BaseHTTPRequestHandler

class Handler(BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', 0))
        body = self.rfile.read(length).decode()
        print(f"ALERT: {body}")
        self.send_response(200)
        self.end_headers()

    def log_message(self, format, *args):
        pass

HTTPServer(('', 8080), Handler).serve_forever()