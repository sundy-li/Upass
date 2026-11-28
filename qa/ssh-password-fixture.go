// Test only: loopback SSH server with an ephemeral host key, synthetic account and no shell.
package main

import (
	"bytes"
	"crypto/ed25519"
	"crypto/rand"
	"fmt"
	"golang.org/x/crypto/ssh"
	"net"
	"os"
	"path/filepath"
)

func must(err error) {
	if err != nil {
		panic(err)
	}
}
func main() {
	root := os.Args[1]
	_, key, err := ed25519.GenerateKey(rand.Reader)
	must(err)
	signer, err := ssh.NewSignerFromKey(key)
	must(err)
	cfg := &ssh.ServerConfig{PasswordCallback: func(c ssh.ConnMetadata, p []byte) (*ssh.Permissions, error) {
		if c.User() == "qa" && string(p) == "synthetic-ssh-fixture" {
			return nil, nil
		}
		return nil, fmt.Errorf("wrong fixture password")
	}}
	cfg.PublicKeyCallback = func(c ssh.ConnMetadata, key ssh.PublicKey) (*ssh.Permissions, error) {
		line, err := os.ReadFile(filepath.Join(root, "agent.pub"))
		if err == nil && c.User() == "qa" {
			expected, _, _, _, err := ssh.ParseAuthorizedKey(line)
			if err == nil && bytes.Equal(expected.Marshal(), key.Marshal()) {
				return nil, nil
			}
		}
		return nil, fmt.Errorf("unknown fixture key")
	}
	cfg.AddHostKey(signer)
	ln, err := net.Listen("tcp4", "127.0.0.1:0")
	must(err)
	port := ln.Addr().(*net.TCPAddr).Port
	must(os.WriteFile(filepath.Join(root, "fixture-pin"), []byte(fmt.Sprintf("[127.0.0.1]:%d %s", port, ssh.MarshalAuthorizedKey(signer.PublicKey()))), 0600))
	must(os.WriteFile(filepath.Join(root, "port"), []byte(fmt.Sprint(port)), 0600))
	for {
		conn, err := ln.Accept()
		must(err)
		go func() {
			defer conn.Close()
			_, chs, reqs, err := ssh.NewServerConn(conn, cfg)
			if err != nil {
				return
			}
			go ssh.DiscardRequests(reqs)
			for ch := range chs {
				if ch.ChannelType() != "session" {
					ch.Reject(ssh.UnknownChannelType, "")
					continue
				}
				s, r, _ := ch.Accept()
				for q := range r {
					if q.Type == "shell" {
						q.Reply(true, nil)
						s.Write([]byte("SSH_FIXTURE_OK\n"))
						s.SendRequest("exit-status", false, []byte{0, 0, 0, 0})
						s.Close()
						return
					}
					q.Reply(false, nil)
				}
			}
		}()
	}
}
