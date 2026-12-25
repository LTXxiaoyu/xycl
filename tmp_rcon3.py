import socket, struct, sys
def rcon(cmd):
    s = socket.create_connection(('127.0.0.1', 25575), timeout=10)
    rid = 1
    def pkt(t, body):
        data = struct.pack('<ii', rid, t) + body.encode('utf-8') + b'\x00\x00'
        return struct.pack('<i', len(data)) + data
    s.sendall(pkt(3, 'xycltest'))
    s.recv(4096)
    s.sendall(pkt(2, cmd))
    n = struct.unpack('<i', s.recv(4))[0]
    body = b''
    while len(body) < n: body += s.recv(n - len(body))
    s.close()
    return body[8:].rstrip(b'\x00').decode('utf-8', 'replace')
if __name__ == '__main__':
    print(rcon(' '.join(sys.argv[1:])))