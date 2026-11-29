#!/usr/bin/env python3
"""Fit normalized character n-gram prototypes to synthetic field labels only.
No third party weights, user data, Python packages or network access.
"""
import hashlib
import math
import pathlib
import struct
import sys

# One supervised cluster per alias family. Output classes are stable (0..5).
CLASSES = [
    ['title titles', 'name displayname', 'service servicename', 'app application', '标题 标题名', '名称 条目名称', '服务 服务名', '平台 平台名'],
    ['username usernames user usernameid', 'login loginid', 'account accounts accountid', 'email mail emailaddress', '用户 用户名', '账号 帐号 账户 帐户', '登录名 登录账号', '邮箱 邮件 电子邮箱'],
    ['password passwords passwd', 'pwd pw', 'pass passcode', '密码 登录密码', '口令 登录口令', '通行码'],
    ['url urls uri', 'website web site', 'link links', 'domain hostname', '网址 网站', '地址 链接', '域名 主机名'],
    ['totp otp totpseed', '2fa mfa', 'otpsecret totpsecret', '动态验证码 动态密钥', '双重验证 两步验证'],
    ['note notes', 'remark remarks', 'description desc', '备注 说明 描述'],
]
D = 1024


def vector(word):
    s = '^' + word.lower() + '$'
    v = [0] * D
    for n in [1, 2, 3]:
        for i in range(len(s) - n + 1):
            h = 2166136261
            for b in s[i:i+n].encode():
                h = ((h ^ b) * 16777619) & 0xffffffff
            v[h % D] += n
    norm = math.sqrt(sum(x*x for x in v))
    return [x/norm for x in v]


def fit():
    rows, classes = [], []
    for k, groups in enumerate(CLASSES):
        for g in groups:
            center = [sum(xs) for xs in zip(*(vector(s) for s in g.split()))]
            norm = math.sqrt(sum(x*x for x in center))
            rows.append(bytes(round(255*x/norm) for x in center))
            classes.append(k)
    return b'UPFIELD1' + struct.pack('<II', D, len(rows)) + bytes(classes) + b''.join(rows)


if __name__ == '__main__':
    data = fit()
    path = pathlib.Path(sys.argv[1]); path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
    print(path, len(data), hashlib.sha256(data).hexdigest())
