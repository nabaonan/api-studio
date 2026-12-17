//! Request-code generation for the 生成代码 window.
//!
//! The window mirrors the original's two-column layout: a list of languages on
//! the left and, on the right, the snippet for the chosen language with its
//! variants (cURL / Httpie / wget / PowerShell and so on) as tabs. Everything
//! here is pure so it can be unit-tested without a window.

use crate::model::{ApiDef, BodyMode};

pub struct CodeLanguage {
    pub name: &'static str,
    pub variants: &'static [&'static str],
}

/// Ordered like the original's list: systems languages first, then the
/// scripting ones, with Shell in the same place.
pub const LANGUAGES: &[CodeLanguage] = &[
    CodeLanguage {
        name: "C",
        variants: &["libcurl"],
    },
    CodeLanguage {
        name: "C++",
        variants: &["libcurl"],
    },
    CodeLanguage {
        name: "Go",
        variants: &["net/http"],
    },
    CodeLanguage {
        name: "HTTP",
        variants: &["raw"],
    },
    CodeLanguage {
        name: "JavaScript",
        variants: &["fetch", "axios", "jQuery"],
    },
    CodeLanguage {
        name: "PHP",
        variants: &["cURL", "Guzzle"],
    },
    CodeLanguage {
        name: "Ruby",
        variants: &["Net::HTTP"],
    },
    CodeLanguage {
        name: "R",
        variants: &["httr", "curl"],
    },
    CodeLanguage {
        name: "Dart",
        variants: &["http"],
    },
    CodeLanguage {
        name: "Shell",
        variants: &["cURL", "cURL-Windows", "Httpie", "wget", "PowerShell"],
    },
    CodeLanguage {
        name: "Java",
        variants: &["OkHttp", "HttpClient"],
    },
    CodeLanguage {
        name: "Swift",
        variants: &["URLSession"],
    },
    CodeLanguage {
        name: "Python",
        variants: &["requests", "http.client"],
    },
    CodeLanguage {
        name: "C#",
        variants: &["HttpClient", "RestSharp"],
    },
    CodeLanguage {
        name: "Objective-C",
        variants: &["NSURLSession"],
    },
    CodeLanguage {
        name: "OCaml",
        variants: &["Cohttp"],
    },
];

/// The language selected when the window first opens (Shell, like the
/// reference).
pub fn default_language() -> usize {
    LANGUAGES
        .iter()
        .position(|language| language.name == "Shell")
        .unwrap_or(0)
}

struct Request {
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    body: Option<String>,
}

fn request(api: &ApiDef) -> Request {
    let method = api.method.to_ascii_uppercase();
    let mut url = api.url.clone();
    let query: Vec<String> = api
        .params
        .iter()
        .filter(|row| row.enabled && !row.key.trim().is_empty())
        .map(|row| format!("{}={}", row.key.trim(), row.value.trim()))
        .collect();
    if !query.is_empty() {
        url.push(if url.contains('?') { '&' } else { '?' });
        url.push_str(&query.join("&"));
    }

    let mut headers: Vec<(String, String)> = api
        .headers
        .iter()
        .filter(|row| row.enabled && !row.key.trim().is_empty())
        .map(|row| (row.key.trim().to_string(), row.value.trim().to_string()))
        .collect();

    let body = if api.body_mode == BodyMode::None {
        None
    } else if api.body_mode == BodyMode::FormUrlEncoded && !api.body_rows.is_empty() {
        Some(
            api.body_rows
                .iter()
                .filter(|row| row.enabled && !row.key.trim().is_empty())
                .map(|row| format!("{}={}", row.key.trim(), row.value.trim()))
                .collect::<Vec<_>>()
                .join("&"),
        )
    } else if api.body.trim().is_empty() {
        None
    } else {
        Some(api.body.clone())
    };

    let cookie = api
        .cookies
        .iter()
        .filter(|row| row.enabled && !row.key.trim().is_empty())
        .map(|row| format!("{}={}", row.key.trim(), row.value.trim()))
        .collect::<Vec<_>>()
        .join("; ");
    if !cookie.is_empty() {
        crate::http::append_cookie_header(&mut headers, &cookie);
    }

    if body.is_some()
        && !headers
            .iter()
            .any(|(key, _)| key.eq_ignore_ascii_case("content-type"))
    {
        let content_type = match api.body_mode {
            BodyMode::FormUrlEncoded => "application/x-www-form-urlencoded",
            BodyMode::Multipart => "multipart/form-data",
            BodyMode::Xml => "application/xml",
            BodyMode::Text => "text/plain",
            _ => "application/json",
        };
        headers.push(("Content-Type".to_string(), content_type.to_string()));
    }

    Request {
        method,
        url,
        headers,
        body,
    }
}

fn single(value: &str) -> String {
    value.replace('\\', "\\\\").replace('\'', "\\'")
}

fn double(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

fn dquote(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

/// One snippet for the chosen language and variant. Unknown combinations fall
/// back to the first variant so a stale index can never blank the window.
pub fn snippet(api: &ApiDef, language: usize, variant: usize) -> String {
    let Some(language) = LANGUAGES.get(language) else {
        return String::new();
    };
    let variant = variant.min(language.variants.len().saturating_sub(1));
    let request = request(api);
    match language.name {
        "C" | "C++" => c_libcurl(&request, language.name == "C++"),
        "Go" => go(&request),
        "HTTP" => raw_http(&request),
        "JavaScript" => match variant {
            1 => javascript_axios(&request),
            2 => javascript_jquery(&request),
            _ => javascript_fetch(&request),
        },
        "PHP" => match variant {
            1 => php_guzzle(&request),
            _ => php_curl(&request),
        },
        "Ruby" => ruby(&request),
        "R" => match variant {
            1 => r_curl(&request),
            _ => r_httr(&request),
        },
        "Dart" => dart(&request),
        "Shell" => match variant {
            1 => curl_windows(&request),
            2 => httpie(&request),
            3 => wget(&request),
            4 => powershell(&request),
            _ => curl(&request),
        },
        "Java" => match variant {
            1 => java_http_client(&request),
            _ => java_okhttp(&request),
        },
        "Swift" => swift(&request),
        "Python" => match variant {
            1 => python_http_client(&request),
            _ => python_requests(&request),
        },
        "C#" => match variant {
            1 => csharp_restsharp(&request),
            _ => csharp_http_client(&request),
        },
        "Objective-C" => objective_c(&request),
        "OCaml" => ocaml(&request),
        _ => curl(&request),
    }
}

// ---------------------------------------------------------------------------
// Shell
// ---------------------------------------------------------------------------

fn curl(request: &Request) -> String {
    let mut out = format!(
        "curl --location --request {} '{}'",
        request.method,
        single(&request.url)
    );
    for (key, value) in &request.headers {
        out.push_str(&format!(
            " \\\n  --header '{}: {}'",
            single(key),
            single(value)
        ));
    }
    if let Some(body) = &request.body {
        out.push_str(&format!(" \\\n  --data-raw '{}'", single(body)));
    }
    out
}

fn curl_windows(request: &Request) -> String {
    let mut out = format!(
        "curl --location --request {} \"{}\"",
        request.method,
        double(&request.url)
    );
    for (key, value) in &request.headers {
        out.push_str(&format!(
            " ^\n  --header \"{}: {}\"",
            double(key),
            double(value)
        ));
    }
    if let Some(body) = &request.body {
        out.push_str(&format!(" ^\n  --data-raw \"{}\"", double(body)));
    }
    out.push_str(" ^\n  --compressed");
    out
}

fn httpie(request: &Request) -> String {
    let mut out = format!("http {} '{}'", request.method, single(&request.url));
    for (key, value) in &request.headers {
        out.push_str(&format!(" \\\n  '{}:{}'", single(key), single(value)));
    }
    if let Some(body) = &request.body {
        out.push_str(&format!(" \\\n  <<< '{}'", single(body)));
    }
    out
}

fn wget(request: &Request) -> String {
    let mut out = format!(
        "wget --method={} -O - \"{}\"",
        request.method,
        double(&request.url)
    );
    for (key, value) in &request.headers {
        out.push_str(&format!(
            " \\\n  --header='{}: {}'",
            single(key),
            single(value)
        ));
    }
    if let Some(body) = &request.body {
        out.push_str(&format!(" \\\n  --body-data='{}'", single(body)));
    }
    out
}

fn powershell(request: &Request) -> String {
    let mut headers = Vec::new();
    for (key, value) in &request.headers {
        headers.push(format!("\"{}\" = \"{}\"", double(key), double(value)));
    }
    let mut out = String::new();
    if !headers.is_empty() {
        out.push_str("$headers = @{\n");
        for header in &headers {
            out.push_str(&format!("    {header}\n"));
        }
        out.push_str("}\n\n");
    }
    out.push_str(&format!(
        "Invoke-RestMethod -Uri '{}' -Method {}",
        single(&request.url),
        request.method
    ));
    if !headers.is_empty() {
        out.push_str(" -Headers $headers");
    }
    if let Some(body) = &request.body {
        out.push_str(&format!(" -Body '{}'", single(body)));
    }
    out
}

// ---------------------------------------------------------------------------
// Web scripting
// ---------------------------------------------------------------------------

fn javascript_fetch(request: &Request) -> String {
    let mut headers = Vec::new();
    for (key, value) in &request.headers {
        headers.push(format!("\"{}\": \"{}\"", double(key), double(value)));
    }
    let body = match &request.body {
        Some(body) => format!("\n  body: \"{}\",", double(body)),
        None => String::new(),
    };
    format!(
        "const response = await fetch(\"{}\", {{\n  method: \"{}\",\n  headers: {{\n    {}\n  }},{}\n}});\nconst data = await response.json();\nconsole.log(data);",
        double(&request.url),
        request.method,
        headers.join(",\n    "),
        body
    )
}

fn javascript_axios(request: &Request) -> String {
    let mut headers = Vec::new();
    for (key, value) in &request.headers {
        headers.push(format!("\"{}\": \"{}\"", double(key), double(value)));
    }
    let data = request
        .body
        .as_ref()
        .map(|body| format!(",\n  data: \"{}\"", double(body)))
        .unwrap_or_default();
    format!(
        "const response = await axios({{\n  method: \"{}\",\n  url: \"{}\",\n  headers: {{\n    {}\n  }}{}\n}});\nconsole.log(response.data);",
        request.method.to_ascii_lowercase(),
        double(&request.url),
        headers.join(",\n    "),
        data
    )
}

fn javascript_jquery(request: &Request) -> String {
    let mut headers = Vec::new();
    for (key, value) in &request.headers {
        headers.push(format!("\"{}\": \"{}\"", double(key), double(value)));
    }
    let body = request
        .body
        .as_ref()
        .map(|body| format!(",\n  data: \"{}\"", double(body)))
        .unwrap_or_default();
    format!(
        "$.ajax({{\n  url: \"{}\",\n  method: \"{}\",\n  headers: {{\n    {}\n  }}{},\n  success: function (data) {{\n    console.log(data);\n  }}\n}});",
        double(&request.url),
        request.method,
        headers.join(",\n    "),
        body
    )
}

fn python_requests(request: &Request) -> String {
    let mut headers = Vec::new();
    for (key, value) in &request.headers {
        headers.push(format!("    \"{}\": \"{}\",", double(key), double(value)));
    }
    let body = request
        .body
        .as_ref()
        .map(|body| format!("    data=\"{}\",\n", double(body)))
        .unwrap_or_default();
    format!(
        "import requests\n\nheaders = {{\n{}\n}}\n\nresponse = requests.request(\n    \"{}\",\n    \"{}\",\n    headers=headers,\n{}    timeout=30,\n)\n\nprint(response.status_code)\nprint(response.text)",
        headers.join("\n"),
        double(&request.method),
        double(&request.url),
        body
    )
}

fn python_http_client(request: &Request) -> String {
    let mut headers = Vec::new();
    for (key, value) in &request.headers {
        headers.push(format!("    \"{}\": \"{}\",", double(key), double(value)));
    }
    let body = request
        .body
        .as_ref()
        .map(|body| format!("payload = \"{}\"\n", double(body)))
        .unwrap_or_else(|| "payload = None\n".to_string());
    let connection = if request.url.starts_with("http://") {
        "HTTPConnection"
    } else {
        "HTTPSConnection"
    };
    format!(
        "import http.client\nimport urllib.parse\n\nurl = urllib.parse.urlparse(\"{}\")\nconn = http.client.{}(url.netloc)\n\nheaders = {{\n{}\n}}\n{}\npath = url.path + (\"?\" + url.query if url.query else \"\")\nconn.request(\"{}\", path, body=payload, headers=headers)\nresponse = conn.getresponse()\nprint(response.status, response.read().decode())",
        double(&request.url),
        connection,
        headers.join("\n"),
        body,
        double(&request.method)
    )
}

fn php_curl(request: &Request) -> String {
    let mut out = format!(
        "$ch = curl_init();\n\ncurl_setopt_array($ch, [\n    CURLOPT_URL => '{}',\n    CURLOPT_RETURNTRANSFER => true,\n    CURLOPT_CUSTOMREQUEST => '{}',",
        single(&request.url),
        request.method
    );
    if !request.headers.is_empty() {
        out.push_str("\n    CURLOPT_HTTPHEADER => [");
        for (key, value) in &request.headers {
            out.push_str(&format!("\n        '{}: {}',", single(key), single(value)));
        }
        out.push_str("\n    ],");
    }
    if let Some(body) = &request.body {
        out.push_str(&format!("\n    CURLOPT_POSTFIELDS => '{}',", single(body)));
    }
    out.push_str("\n]);\n\n$response = curl_exec($ch);\ncurl_close($ch);\necho $response;");
    out
}

fn php_guzzle(request: &Request) -> String {
    let mut headers = Vec::new();
    for (key, value) in &request.headers {
        headers.push(format!("        '{}' => '{}',", single(key), single(value)));
    }
    let body = request
        .body
        .as_ref()
        .map(|body| format!("\n    'body' => '{}',", single(body)))
        .unwrap_or_default();
    format!(
        "$client = new \\GuzzleHttp\\Client();\n$response = $client->request('{}', '{}', [\n    'headers' => [\n{}\n    ],{}\n]);\necho $response->getBody();",
        request.method,
        single(&request.url),
        headers.join("\n"),
        body
    )
}

fn ruby(request: &Request) -> String {
    let mut out = format!(
        "require 'net/http'\nrequire 'uri'\n\nuri = URI.parse('{}')\nhttp = Net::HTTP.new(uri.host, uri.port)\nhttp.use_ssl = uri.scheme == 'https'\n\nrequest = Net::HTTP::{} .new(uri.request_uri)",
        single(&request.url),
        title_case(&request.method)
    );
    for (key, value) in &request.headers {
        out.push_str(&format!(
            "\nrequest['{}'] = '{}'",
            single(key),
            single(value)
        ));
    }
    if let Some(body) = &request.body {
        out.push_str(&format!("\nrequest.body = '{}'", single(body)));
    }
    out.push_str("\n\nresponse = http.request(request)\nputs response.body");
    out
}

fn r_httr(request: &Request) -> String {
    let mut headers = Vec::new();
    for (key, value) in &request.headers {
        headers.push(format!(
            "  add_headers(`{}` = \"{}\")",
            single(key),
            double(value)
        ));
    }
    let mut out = format!(
        "library(httr)\n\nresponse <- {}(\"{}\"",
        match request.method.as_str() {
            "GET" => "GET",
            "POST" => "POST",
            "PUT" => "PUT",
            "DELETE" => "DELETE",
            "PATCH" => "PATCH",
            _ => "VERB",
        },
        single(&request.url)
    );
    if request.method == "PATCH" {
        out.push_str(", verb = \"PATCH\"");
    }
    for header in &headers {
        out.push_str(&format!(",\n{header}"));
    }
    if let Some(body) = &request.body {
        out.push_str(&format!(",\n  body = \"{}\"", double(body)));
    }
    out.push_str(")\n\ncontent(response)");
    out
}

fn r_curl(request: &Request) -> String {
    let mut out = format!(
        "library(curl)\n\nh <- new_handle()\nhandle_setopt(h, customrequest = \"{}\")",
        request.method
    );
    if !request.headers.is_empty() {
        out.push_str("\nhandle_setheaders(h");
        for (key, value) in &request.headers {
            out.push_str(&format!(", \"{}: {}\"", single(key), single(value)));
        }
        out.push(')');
    }
    if let Some(body) = &request.body {
        out.push_str(&format!(
            "\nhandle_setopt(h, postfields = \"{}\")",
            double(body)
        ));
    }
    out.push_str(&format!(
        "\n\nresponse <- curl_fetch_memory(\"{}\", handle = h)\nrawToChar(response$content)",
        double(&request.url)
    ));
    out
}

fn dart(request: &Request) -> String {
    let mut headers = Vec::new();
    for (key, value) in &request.headers {
        headers.push(format!("  '{}': '{}',", single(key), single(value)));
    }
    let body = request
        .body
        .as_ref()
        .map(|body| format!("body: '{}',", single(body)))
        .unwrap_or_default();
    format!(
        "import 'package:http/http.dart' as http;\n\nfinal response = await http.{}(\n  Uri.parse('{}'),\n  headers: {{\n{}\n  }},\n{}\n);\nprint(response.body);",
        request.method.to_ascii_lowercase(),
        single(&request.url),
        headers.join("\n"),
        body
    )
}

// ---------------------------------------------------------------------------
// JVM / Apple / .NET
// ---------------------------------------------------------------------------

fn java_okhttp(request: &Request) -> String {
    let mut code = format!(
        "OkHttpClient client = new OkHttpClient();\n\nRequestBody body = RequestBody.create(\n    \"{}\",\n    MediaType.parse(\"{}\")\n);\n",
        dquote(request.body.as_deref().unwrap_or("")),
        request
            .headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case("content-type"))
            .map(|(_, value)| dquote(value))
            .unwrap_or_else(|| "application/json".to_string())
    );
    code.push_str(&format!(
        "\nRequest request = new Request.Builder()\n    .url(\"{}\")\n    .method(\"{}\", {})\n",
        dquote(&request.url),
        request.method,
        if request.body.is_some() {
            "body"
        } else {
            "null"
        }
    ));
    for (key, value) in &request.headers {
        code.push_str(&format!(
            "    .addHeader(\"{}\", \"{}\")\n",
            dquote(key),
            dquote(value)
        ));
    }
    code.push_str("\n    .build();\n\nResponse response = client.newCall(request).execute();\nSystem.out.println(response.body().string());");
    code
}

fn java_http_client(request: &Request) -> String {
    let mut headers = String::new();
    for (key, value) in &request.headers {
        headers.push_str(&format!(
            "        .header(\"{}\", \"{}\")\n",
            dquote(key),
            dquote(value)
        ));
    }
    format!(
        "HttpClient client = HttpClient.newHttpClient();\n\nHttpRequest request = HttpRequest.newBuilder()\n        .uri(URI.create(\"{}\"))\n        .method(\"{}\", {})\n{}\n        .build();\n\nHttpResponse<String> response = client.send(request, HttpResponse.BodyHandlers.ofString());\nSystem.out.println(response.body());",
        dquote(&request.url),
        request.method,
        if request.body.is_some() {
            "HttpRequest.BodyPublishers.ofString(\"\")"
        } else {
            "HttpRequest.BodyPublishers.noBody()"
        },
        headers
    )
}

fn swift(request: &Request) -> String {
    let mut out = format!(
        "var request = URLRequest(url: URL(string: \"{}\")!)\nrequest.httpMethod = \"{}\"",
        double(&request.url),
        request.method
    );
    for (key, value) in &request.headers {
        out.push_str(&format!(
            "\nrequest.setValue(\"{}\", forHTTPHeaderField: \"{}\")",
            double(value),
            double(key)
        ));
    }
    if let Some(body) = &request.body {
        out.push_str(&format!(
            "\nrequest.httpBody = \"{}\".data(using: .utf8)",
            double(body)
        ));
    }
    out.push_str("\n\nlet (data, response) = try await URLSession.shared.data(for: request)\nprint(String(data: data, encoding: .utf8) ?? \"\")");
    out
}

fn csharp_http_client(request: &Request) -> String {
    let mut out = format!(
        "using var client = new HttpClient();\nusing var request = new HttpRequestMessage(new HttpMethod(\"{}\"), \"{}\");",
        dquote(&request.method),
        dquote(&request.url)
    );
    for (key, value) in &request.headers {
        out.push_str(&format!(
            "\nrequest.Headers.TryAddWithoutValidation(\"{}\", \"{}\");",
            dquote(key),
            dquote(value)
        ));
    }
    if let Some(body) = &request.body {
        out.push_str(&format!(
            "\nrequest.Content = new StringContent(\"{}\", Encoding.UTF8, \"application/json\");",
            dquote(body)
        ));
    }
    out.push_str("\n\nusing var response = await client.SendAsync(request);\nConsole.WriteLine(await response.Content.ReadAsStringAsync());");
    out
}

fn csharp_restsharp(request: &Request) -> String {
    let mut out = format!(
        "var client = new RestClient(\"{}\");\nvar request = new RestRequest(\"{}\", Method.{});",
        dquote(&request.url),
        "",
        title_case(&request.method)
    );
    for (key, value) in &request.headers {
        out.push_str(&format!(
            "\nrequest.AddHeader(\"{}\", \"{}\");",
            dquote(key),
            dquote(value)
        ));
    }
    if let Some(body) = &request.body {
        out.push_str(&format!(
            "\nrequest.AddStringBody(\"{}\", ContentType.Json);",
            dquote(body)
        ));
    }
    out.push_str("\n\nvar response = await client.ExecuteAsync(request);\nConsole.WriteLine(response.Content);");
    out
}

fn objective_c(request: &Request) -> String {
    let mut out = format!(
        "NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:[NSURL URLWithString:@\"{}\"]];\n[request setHTTPMethod:@\"{}\"];",
        double(&request.url),
        double(&request.method)
    );
    for (key, value) in &request.headers {
        out.push_str(&format!(
            "\n[request setValue:@\"{}\" forHTTPHeaderField:@\"{}\"];",
            double(value),
            double(key)
        ));
    }
    if let Some(body) = &request.body {
        out.push_str(&format!(
            "\n[request setHTTPBody:[@\"{}\" dataUsingEncoding:NSUTF8StringEncoding]];",
            double(body)
        ));
    }
    out.push_str("\n\nNSURLSessionDataTask *task = [[NSURLSession sharedSession] dataTaskWithRequest:request completionHandler:^(NSData *data, NSURLResponse *response, NSError *error) {\n    NSLog(@\"%@\", [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding]);\n}];\n[task resume];");
    out
}

// ---------------------------------------------------------------------------
// Systems
// ---------------------------------------------------------------------------

fn go(request: &Request) -> String {
    let mut headers = String::new();
    for (key, value) in &request.headers {
        headers.push_str(&format!(
            "req.Header.Set(\"{}\", \"{}\")\n",
            double(key),
            double(value)
        ));
    }
    let body = match &request.body {
        Some(body) => format!("strings.NewReader(\"{}\")", double(body)),
        None => "nil".to_string(),
    };
    format!(
        "package main\n\nimport (\n    \"fmt\"\n    \"io\"\n    \"net/http\"\n    \"strings\"\n)\n\nfunc main() {{\n    req, _ := http.NewRequest(\"{}\", \"{}\", {})\n{}    resp, err := http.DefaultClient.Do(req)\n    if err != nil {{\n        panic(err)\n    }}\n    defer resp.Body.Close()\n    body, _ := io.ReadAll(resp.Body)\n    fmt.Println(resp.Status, string(body))\n}}",
        request.method,
        double(&request.url),
        body,
        headers
    )
}

fn c_libcurl(request: &Request, plus_plus: bool) -> String {
    let mut code = String::new();
    code.push_str("#include <curl/curl.h>\n\n");
    if plus_plus {
        code.push_str("int main() {\n");
    } else {
        code.push_str("int main(void) {\n");
    }
    code.push_str("    CURL *curl = curl_easy_init();\n");
    code.push_str(&format!(
        "    curl_easy_setopt(curl, CURLOPT_URL, \"{}\");\n",
        double(&request.url)
    ));
    code.push_str("    curl_easy_setopt(curl, CURLOPT_CUSTOMREQUEST, ");
    code.push_str(&format!("\"{}\");\n", double(&request.method)));
    if !request.headers.is_empty() {
        code.push_str("    struct curl_slist *headers = NULL;\n");
        for (key, value) in &request.headers {
            code.push_str(&format!(
                "    headers = curl_slist_append(headers, \"{}: {}\");\n",
                double(key),
                double(value)
            ));
        }
        code.push_str("    curl_easy_setopt(curl, CURLOPT_HTTPHEADER, headers);\n");
    }
    if let Some(body) = &request.body {
        code.push_str(&format!(
            "    curl_easy_setopt(curl, CURLOPT_POSTFIELDS, \"{}\");\n",
            double(body)
        ));
    }
    code.push_str("    CURLcode result = curl_easy_perform(curl);\n    curl_easy_cleanup(curl);\n    return (int)result;\n}");
    code
}

fn ocaml(request: &Request) -> String {
    let mut headers = String::new();
    for (key, value) in &request.headers {
        headers.push_str(&format!(
            "  (\"{}\", \"{}\");\n",
            double(key),
            double(value)
        ));
    }
    let body = request
        .body
        .as_ref()
        .map(|body| format!("  ~body:(Cohttp_lwt.Body.of_string \"{}\")\n", double(body)))
        .unwrap_or_default();
    format!(
        "open Lwt\nopen Cohttp\nopen Cohttp_lwt_unix\n\nlet headers = Header.of_list [\n{}]\n\nlet main () =\n  let uri = Uri.of_string \"{}\" in\n  let (response, body) =\n    Client.call ~headers\n{}      `{} uri\n    |> Lwt_main.run\n  in\n  let body = Body.to_string body |> Lwt_main.run in\n  Printf.printf \"%s\\n%s\\n\" (Code.string_of_status response.status) body\n\nlet () = Lwt_main.run (main ())",
        headers,
        double(&request.url),
        body,
        title_case(&request.method)
    )
}

fn raw_http(request: &Request) -> String {
    let target = request.url.replace("https://", "").replace("http://", "");
    let (host, path) = match target.split_once('/') {
        Some((host, path)) => (host.to_string(), format!("/{path}")),
        None => (target.clone(), "/".to_string()),
    };
    let mut out = format!("{} {} HTTP/1.1\nHost: {}\n", request.method, path, host);
    for (key, value) in &request.headers {
        out.push_str(&format!("{key}: {value}\n"));
    }
    if let Some(body) = &request.body {
        out.push_str(&format!("\n{body}"));
    }
    out
}

fn title_case(method: &str) -> String {
    let mut chars = method.chars();
    match chars.next() {
        Some(first) => {
            first.to_ascii_uppercase().to_string() + &chars.as_str().to_ascii_lowercase()
        }
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo() -> ApiDef {
        let mut api = ApiDef::empty(1, 1, "创建用户");
        api.method = "POST".to_string();
        api.url = "{{baseUrl}}/users".to_string();
        api.headers = vec![crate::model::KvRow::new(
            "Authorization",
            "Bearer token",
            "",
        )];
        api.body_mode = BodyMode::Json;
        api.body = "{\"name\":\"Ada\"}".to_string();
        api.params = vec![crate::model::KvRow::new("limit", "10", "")];
        api
    }

    #[test]
    fn every_language_and_variant_produces_code() {
        for (index, language) in LANGUAGES.iter().enumerate() {
            for variant in 0..language.variants.len() {
                let code = snippet(&demo(), index, variant);
                assert!(
                    code.len() > 24,
                    "{} / {} came out empty",
                    language.name,
                    language.variants[variant]
                );
                assert!(
                    code.contains("/users"),
                    "{} / {} lost the URL",
                    language.name,
                    language.variants[variant]
                );
            }
        }
    }

    #[test]
    fn generated_code_carries_the_cookie_tab() {
        let mut api = demo();
        api.headers
            .push(crate::model::KvRow::new("Cookie", "typed=1", ""));
        api.cookies = vec![
            crate::model::KvRow::new("session", "abc", ""),
            crate::model::KvRow::new("skip", "me", ""),
        ];
        api.cookies[1].enabled = false;
        let request = request(&api);
        let cookie = request
            .headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case("cookie"))
            .map(|(_, value)| value.as_str())
            .unwrap_or_default();
        assert_eq!(cookie, "typed=1; session=abc");
        let shell = LANGUAGES
            .iter()
            .position(|language| language.name == "Shell")
            .unwrap();
        let code = snippet(&api, shell, 0);
        assert!(code.contains("Cookie: typed=1; session=abc"));
    }

    #[test]
    fn shell_has_the_five_reference_variants_and_curl_keeps_request_data() {
        let shell = LANGUAGES
            .iter()
            .position(|language| language.name == "Shell")
            .unwrap();
        assert_eq!(
            LANGUAGES[shell].variants,
            &["cURL", "cURL-Windows", "Httpie", "wget", "PowerShell"]
        );
        let code = snippet(&demo(), shell, 0);
        assert!(code.contains("--request POST"));
        assert!(code.contains("limit=10"));
        assert!(code.contains("Authorization: Bearer token"));
        assert!(code.contains("{\"name\":\"Ada\"}"));
    }

    #[test]
    fn default_language_is_shell() {
        assert_eq!(LANGUAGES[default_language()].name, "Shell");
    }

    #[test]
    fn unknown_language_falls_back_to_a_safe_empty_string() {
        assert!(snippet(&demo(), 999, 0).is_empty());
    }
}
